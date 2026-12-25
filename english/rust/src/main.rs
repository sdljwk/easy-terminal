//! Main CLI dispatcher for Easy Terminal (easy-terminal / lx-en) — Rust native single binary.

mod hotkeys;
mod json;
mod parser;
mod reference;
mod renderer;
mod shell_init;
mod shell_syntax;
mod store;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use hotkeys as HK;
use json::Value;
use parser as P;
use renderer as R;
use shell_init as SI;
use shell_syntax as SS;
use store::{self as S, CmdEntry, RuntimeBundle};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn flag_dict_from_list(raw_flags: &[String]) -> Value {
    let mut map = BTreeMap::new();
    for item in raw_flags {
        let parts: Vec<&str> = item.splitn(3, ':').map(|s| s.trim()).collect();
        if parts.len() >= 3 && !parts[0].is_empty() {
            map.insert(
                parts[0].to_string(),
                Value::Array(vec![
                    Value::Str(parts[1].to_string()),
                    Value::Str(parts[2].to_string()),
                ]),
            );
        }
    }
    Value::Object(map)
}

fn save_entry_to_target(cmd_name: &str, entry: Value, local: bool) -> PathBuf {
    if local {
        let target = S::find_project_local_dict(None)
            .unwrap_or_else(|| env::current_dir().unwrap_or_default().join(".lx-en.json"));
        let mut data = S::load_json(&target).unwrap_or_else(|| {
            let mut m = BTreeMap::new();
            m.insert("commands".to_string(), Value::empty_object());
            Value::Object(m)
        });
        if data.as_object().is_none() {
            data = Value::empty_object();
        }
        let has_commands_obj = data.get("commands").and_then(|v| v.as_object()).is_some();
        if !has_commands_obj {
            let old = data.clone();
            let mut wrapped = BTreeMap::new();
            wrapped.insert("commands".to_string(), old);
            data = Value::Object(wrapped);
        }
        if let Some(cm) = data
            .as_object_mut()
            .and_then(|m| m.get_mut("commands"))
            .and_then(|v| v.as_object_mut())
        {
            cm.insert(cmd_name.to_string(), entry);
        }
        let _ = S::save_json(&target, &data);
        return target;
    }
    let mut custom = S::load_custom_dict();
    if let Some(m) = custom.as_object_mut() {
        m.insert(cmd_name.to_string(), entry);
    }
    let _ = S::save_json(&S::custom_dict_file(), &custom);
    S::custom_dict_file()
}

fn handle_packs(args: &[String]) {
    if args.len() >= 2 && (args[0] == "enable" || args[0] == "disable") {
        let action = args[0].as_str();
        let name = args[1].to_ascii_lowercase();
        if name == "core" && action == "disable" {
            println!("\n  {}\n", R::red("The core pack must stay enabled."));
            std::process::exit(1);
        }
        S::set_pack_enabled(&name, action == "enable");
        let label = if action == "enable" {
            "enabled"
        } else {
            "disabled"
        };
        println!("\n  {} {} {label}\n", R::green("Pack"), R::bold(&name));
        return;
    }

    let items = S::list_all_packs();
    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!(
        "  {}  {}",
        R::yellow("Command packs"),
        R::dim(&format!("({} packs)", items.len()))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    for item in &items {
        let state = if item.enabled {
            R::green("on")
        } else {
            R::dim("off")
        };
        let src = if item.source == "builtin" {
            "built-in"
        } else {
            "user"
        };
        println!(
            "  [{state}] {}  {}  — {} commands / {} aliases / {} warnings",
            R::bold(&R::cyan(&item.name)),
            R::dim(&format!("{src} v{}", item.version)),
            item.commands,
            item.aliases,
            item.danger
        );
        if !item.description.is_empty() {
            println!("       {}", R::dim(&item.description));
        }
    }
    println!(" {}", R::dim(&format!("├{rule}┤")));
    println!(
        "  {}",
        R::dim("Try lx-en --packs disable cloud or lx-en --packs enable cloud")
    );
    println!(" {}", R::cyan(&format!("╰{rule}╯")));
    println!();
}

fn handle_list_custom(bundle: &RuntimeBundle) {
    let custom = S::load_custom_dict();
    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!(
        "  {}  {}",
        R::yellow("Custom commands"),
        R::dim(&S::custom_dict_file().to_string_lossy())
    );
    if let Some(ref p) = bundle.project_path {
        println!(
            "  {} {} ({} entries)",
            R::magenta("Project dictionary"),
            p.to_string_lossy(),
            bundle.project_keys.len()
        );
    }
    println!(" {}", R::dim(&format!("├{rule}┤")));
    match custom.as_object() {
        Some(map) if !map.is_empty() => {
            for (k, v) in map {
                let desc = v.get_str("desc").unwrap_or("");
                let ety = v.get_str("etymology").unwrap_or(k);
                let fc = v
                    .get("flags")
                    .and_then(|x| x.as_object())
                    .map(|m| m.len())
                    .unwrap_or(0);
                println!(
                    "  {:<18} {}  —  {}  {}",
                    R::cyan(k),
                    ety,
                    desc,
                    R::dim(&format!("({fc} flags)"))
                );
            }
        }
        _ => {
            println!(
                "  {}",
                R::dim(
                    r#"No custom entries. Try lx-en --add mytool --en "My Tool" --desc "My tool""#
                )
            );
        }
    }
    println!(" {}", R::cyan(&format!("╰{rule}╯")));
    println!();
}

fn prompt_line(prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_string()),
    }
}

fn handle_add_custom(args: &[String]) {
    if args.is_empty() {
        println!(
            "\n  {}\n",
            R::red(
                r#"Usage: lx-en --add <name> [--en expansion] [--desc description] [--flag "-a:all:all"] [--example "command::description"] [--history hint] [--local] [--ai]"#
            )
        );
        std::process::exit(1);
    }
    let cmd_name = &args[0];
    let rest = &args[1..];
    let mut en = String::new();
    let mut desc = String::new();
    let mut history = String::new();
    let mut case_tip = String::new();
    let mut raw_flags = Vec::new();
    let mut examples: Vec<Value> = Vec::new();
    let mut local = false;
    let mut use_ai = false;

    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--en" if i + 1 < rest.len() => {
                en = rest[i + 1].clone();
                i += 2;
            }
            "--desc" if i + 1 < rest.len() => {
                desc = rest[i + 1].clone();
                i += 2;
            }
            "--history" if i + 1 < rest.len() => {
                history = rest[i + 1].clone();
                i += 2;
            }
            "--case" if i + 1 < rest.len() => {
                case_tip = rest[i + 1].clone();
                i += 2;
            }
            "--flag" if i + 1 < rest.len() => {
                raw_flags.push(rest[i + 1].clone());
                i += 2;
            }
            "--example" if i + 1 < rest.len() => {
                let val = &rest[i + 1];
                if let Some((c_ex, d_ex)) = val.split_once("::") {
                    examples.push(Value::Array(vec![
                        Value::Str(c_ex.trim().to_string()),
                        Value::Str(d_ex.trim().to_string()),
                    ]));
                } else {
                    examples.push(Value::Array(vec![
                        Value::Str(val.trim().to_string()),
                        Value::Str(String::new()),
                    ]));
                }
                i += 2;
            }
            "--local" => {
                local = true;
                i += 1;
            }
            "--ai" => {
                use_ai = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    if use_ai && desc.is_empty() {
        let mut bundle = S::load_runtime_bundle(true);
        if let Some(ai_entry) = P::ai_fetch_command_entry(cmd_name, &mut bundle.cache) {
            let target = save_entry_to_target(cmd_name, ai_entry, local);
            println!(
                "\n  {} {} → {}\n",
                R::green("AI entry saved to"),
                R::bold(cmd_name),
                R::dim(&target.to_string_lossy())
            );
            return;
        }
        println!(
            "\n  {}\n",
            R::red("The AI tool returned no valid entry. Add one manually.")
        );
        std::process::exit(1);
    }

    if en.is_empty()
        && desc.is_empty()
        && raw_flags.is_empty()
        && examples.is_empty()
        && history.is_empty()
    {
        en = match prompt_line(&R::bold(&format!(
            "  [{cmd_name}] Expansion (e.g. [M]y [T]ool) > "
        ))) {
            Some(s) => s,
            None => return,
        };
        desc = match prompt_line(&R::bold(&format!("  [{cmd_name}] Description > "))) {
            Some(s) => s,
            None => return,
        };
        history = prompt_line(&R::dim(&format!("  [{cmd_name}] Memory aid (optional) > ")))
            .unwrap_or_default();
    }

    let mut entry = BTreeMap::new();
    entry.insert(
        "etymology".to_string(),
        Value::Str(if en.is_empty() { cmd_name.clone() } else { en }),
    );
    entry.insert(
        "desc".to_string(),
        Value::Str(if desc.is_empty() {
            "Custom command".to_string()
        } else {
            desc
        }),
    );
    entry.insert("flags".to_string(), flag_dict_from_list(&raw_flags));
    entry.insert("examples".to_string(), Value::Array(examples));
    if !history.is_empty() {
        entry.insert("history".to_string(), Value::Str(history));
    }
    if !case_tip.is_empty() {
        entry.insert("case_tip".to_string(), Value::Str(case_tip));
    }

    let target = save_entry_to_target(cmd_name, Value::Object(entry), local);
    println!(
        "\n  {} {} → {}\n",
        R::green("Entry saved to"),
        R::bold(&R::cyan(cmd_name)),
        R::dim(&target.to_string_lossy())
    );
}

fn entry_to_json(e: &CmdEntry) -> Value {
    let mut m = BTreeMap::new();
    m.insert("etymology".to_string(), Value::Str(e.etymology.clone()));
    m.insert("desc".to_string(), Value::Str(e.desc.clone()));
    if let Some(ref h) = e.history {
        m.insert("history".to_string(), Value::Str(h.clone()));
    }
    if let Some(ref c) = e.case_tip {
        m.insert("case_tip".to_string(), Value::Str(c.clone()));
    }
    let mut f = BTreeMap::new();
    for (k, (en, desc)) in &e.flags {
        f.insert(
            k.clone(),
            Value::Array(vec![Value::Str(en.clone()), Value::Str(desc.clone())]),
        );
    }
    m.insert("flags".to_string(), Value::Object(f));
    let ex: Vec<Value> = e
        .examples
        .iter()
        .map(|(c, d)| Value::Array(vec![Value::Str(c.clone()), Value::Str(d.clone())]))
        .collect();
    m.insert("examples".to_string(), Value::Array(ex));
    Value::Object(m)
}

fn handle_edit_custom(cmd_name: &str, bundle: &RuntimeBundle) {
    let mut custom = S::load_custom_dict();
    let base = custom
        .get(cmd_name)
        .cloned()
        .or_else(|| bundle.commands.get(cmd_name).map(entry_to_json))
        .unwrap_or_else(|| {
            let mut m = BTreeMap::new();
            m.insert("etymology".to_string(), Value::Str(cmd_name.to_string()));
            m.insert("desc".to_string(), Value::Str(String::new()));
            m.insert("flags".to_string(), Value::empty_object());
            m.insert("examples".to_string(), Value::Array(Vec::new()));
            m.insert("history".to_string(), Value::Str(String::new()));
            Value::Object(m)
        });
    let editor = env::var("VISUAL")
        .or_else(|_| env::var("EDITOR"))
        .unwrap_or_else(|_| "nano".to_string());
    let tmp = env::temp_dir().join(format!("lx_en_edit_{}.json", std::process::id()));
    if fs::write(&tmp, base.to_json_pretty()).is_err() {
        println!("\n  {}\n", R::red("Could not create a temporary file."));
        std::process::exit(1);
    }
    let status = Command::new(&editor).arg(&tmp).status();
    match status {
        Ok(s) if s.success() => {
            let content = fs::read_to_string(&tmp).unwrap_or_default();
            match json::parse(&content) {
                Ok(parsed) if parsed.as_object().is_some() => {
                    if let Some(cm) = custom.as_object_mut() {
                        cm.insert(cmd_name.to_string(), parsed);
                    }
                    let _ = S::save_json(&S::custom_dict_file(), &custom);
                    println!(
                        "\n  {} {}\n",
                        R::green("Updated entry"),
                        R::bold(&R::cyan(cmd_name))
                    );
                }
                Ok(_) => {
                    println!("\n  {}\n", R::red("Expected a JSON object."));
                    let _ = fs::remove_file(&tmp);
                    std::process::exit(1);
                }
                Err(e) => {
                    println!("\n  {} {e}\n", R::red("Invalid JSON. Changes discarded."));
                    let _ = fs::remove_file(&tmp);
                    std::process::exit(1);
                }
            }
        }
        _ => println!("\n  {}\n", R::red("Editor failed. Changes discarded.")),
    }
    let _ = fs::remove_file(&tmp);
}

fn handle_del_custom(cmd_name: &str) {
    let mut custom = S::load_custom_dict();
    let removed = custom
        .as_object_mut()
        .and_then(|m| m.remove(cmd_name))
        .is_some();
    if !removed {
        println!("\n  {} {cmd_name}\n", R::yellow("No custom entry for"));
        return;
    }
    let _ = S::save_json(&S::custom_dict_file(), &custom);
    println!("\n  {} {}\n", R::green("Deleted entry"), R::bold(cmd_name));
}

fn handle_export_import(mode: &str, path_str: &str) {
    let p = if let Some(rest) = path_str.strip_prefix("~/") {
        S::home_dir().join(rest)
    } else {
        PathBuf::from(path_str)
    };
    if mode == "export" {
        let custom = S::load_custom_dict();
        let count = custom.as_object().map(|m| m.len()).unwrap_or(0);
        let _ = S::save_json(&p, &custom);
        println!(
            "\n  {} {count} entries → {}\n",
            R::green("Exported"),
            p.to_string_lossy()
        );
        return;
    }
    match S::load_json(&p) {
        Some(data) if data.as_object().is_some() => {
            let mut custom = S::load_custom_dict();
            let mut added = 0usize;
            if let (Some(src), Some(dst)) = (data.as_object(), custom.as_object_mut()) {
                for (k, v) in src {
                    if v.as_object().is_some() {
                        dst.insert(k.clone(), v.clone());
                        added += 1;
                    }
                }
            }
            let _ = S::save_json(&S::custom_dict_file(), &custom);
            println!(
                "\n  {} {added} entries ← {}\n",
                R::green("Imported"),
                p.to_string_lossy()
            );
        }
        _ => {
            println!(
                "\n  {} {}\n",
                R::red("Expected a JSON object in"),
                p.to_string_lossy()
            );
            std::process::exit(1);
        }
    }
}

fn show_notebook() {
    let book = S::load_json(&S::notebook_file()).unwrap_or_else(Value::empty_object);
    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    let count = book.as_object().map(|m| m.len()).unwrap_or(0);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!(
        "  {}  {}",
        R::yellow("Study notebook"),
        R::dim(&format!("({count} entries)"))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    match book.as_object() {
        Some(map) if !map.is_empty() => {
            let mut ranked: Vec<(&String, &Value)> = map.iter().collect();
            ranked.sort_by(|a, b| {
                let ca = a.1.get("count").and_then(|v| v.as_i64()).unwrap_or(0);
                let cb = b.1.get("count").and_then(|v| v.as_i64()).unwrap_or(0);
                cb.cmp(&ca).then_with(|| a.0.cmp(b.0))
            });
            for (name, info) in ranked.into_iter().take(20) {
                let cnt = info.get("count").and_then(|v| v.as_i64()).unwrap_or(1);
                let desc = info.get_str("desc").unwrap_or("");
                let last_seen = info.get_str("last_seen").unwrap_or("");
                println!(
                    "  {:<18} {:<12} {desc}  {}",
                    R::cyan(name),
                    R::yellow(&format!("{cnt} lookups")),
                    R::dim(last_seen)
                );
            }
        }
        _ => println!("  {}", R::dim("Look up a command to start your notebook.")),
    }
    println!(" {}", R::cyan(&format!("╰{rule}╯")));
    println!();
}

fn run_quiz(bundle: &RuntimeBundle) {
    let book = S::load_json(&S::notebook_file()).unwrap_or_else(Value::empty_object);
    let pool: Vec<String> = match book.as_object() {
        Some(m) if m.len() >= 3 => m.keys().cloned().collect(),
        _ => bundle.commands.keys().cloned().collect(),
    };
    if pool.is_empty() {
        println!("{}", R::dim("No entries available."));
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    let cmd = &pool[nanos % pool.len()];
    let (ety, desc, history) = if let Some(info) = bundle.commands.get(cmd) {
        (
            info.etymology.clone(),
            info.desc.clone(),
            info.history.clone(),
        )
    } else if let Some(v) = book.get(cmd) {
        (
            v.get_str("etymology").unwrap_or(cmd).to_string(),
            v.get_str("desc").unwrap_or("").to_string(),
            None,
        )
    } else {
        (cmd.clone(), String::new(), None)
    };
    println!();
    println!(
        "  {} What does {} stand for and what does it do?",
        R::yellow("Quiz"),
        R::bold(&R::cyan(cmd))
    );
    if io::stdin().is_terminal() {
        if prompt_line(&R::dim("  Press Enter to reveal the answer...")).is_none() {
            println!();
            return;
        }
    }
    println!(
        "  {} {}  —  {desc}",
        R::green("Answer"),
        R::highlight_etymology(&ety)
    );
    if let Some(h) = history {
        println!("  {} {h}", R::magenta("Hint"));
    }
    println!();
}

fn handle_save_last(args: &[String]) {
    let mut local = false;
    let mut cmd_override = String::new();
    let mut en = String::new();
    let mut desc = String::new();
    let mut history = String::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--local" => {
                local = true;
                i += 1;
            }
            "--en" if i + 1 < args.len() => {
                en = args[i + 1].clone();
                i += 2;
            }
            "--desc" if i + 1 < args.len() => {
                desc = args[i + 1].clone();
                i += 2;
            }
            "--history" if i + 1 < args.len() => {
                history = args[i + 1].clone();
                i += 2;
            }
            other => {
                if !cmd_override.is_empty() {
                    cmd_override.push(' ');
                }
                cmd_override.push_str(other);
                i += 1;
            }
        }
    }
    let last_cmd = if !cmd_override.trim().is_empty() {
        cmd_override.trim().to_string()
    } else {
        S::read_last_history_command().0
    };
    if last_cmd.is_empty() {
        println!(
            "\n  {}\n",
            R::red(r#"No previous command. Try lx-en --save-last "command"）。"#)
        );
        std::process::exit(1);
    }
    let tokens = P::safe_tokenize(&last_cmd);
    let mut key = tokens.first().cloned().unwrap_or_else(|| {
        last_cmd
            .split_whitespace()
            .next()
            .unwrap_or("cmd")
            .to_string()
    });
    if desc.is_empty() && io::stdin().is_terminal() {
        println!("\n  {} {}", R::cyan("Previous command"), R::bold(&last_cmd));
        if let Some(k_in) = prompt_line(&R::bold(&format!("  Entry name [{key}] > "))) {
            if !k_in.is_empty() {
                key = k_in;
            }
        } else {
            return;
        }
        desc = prompt_line(&R::bold("  Description > ")).unwrap_or_default();
        en = prompt_line(&R::dim("  Expansion (optional) > ")).unwrap_or_default();
        history = prompt_line(&R::dim("  Memory aid (optional) > ")).unwrap_or_default();
    }
    let mut entry = BTreeMap::new();
    entry.insert(
        "etymology".to_string(),
        Value::Str(if en.is_empty() { key.clone() } else { en }),
    );
    entry.insert(
        "desc".to_string(),
        Value::Str(if desc.is_empty() {
            format!("From history: {last_cmd}")
        } else {
            desc.clone()
        }),
    );
    entry.insert("flags".to_string(), Value::empty_object());
    entry.insert(
        "examples".to_string(),
        Value::Array(vec![Value::Array(vec![
            Value::Str(last_cmd),
            Value::Str(if desc.is_empty() {
                "Saved command".to_string()
            } else {
                desc
            }),
        ])]),
    );
    if !history.is_empty() {
        entry.insert("history".to_string(), Value::Str(history));
    }
    let target = save_entry_to_target(&key, Value::Object(entry), local);
    println!(
        "\n  {} {} → {}\n",
        R::green("Saved previous command to"),
        R::bold(&R::cyan(&key)),
        R::dim(&target.to_string_lossy())
    );
}

fn handle_fix(args: &[String], bundle: &mut RuntimeBundle) {
    let (last_cmd, exit_code) = if !args.is_empty() {
        (args.join(" "), None)
    } else {
        S::read_last_history_command()
    };
    if last_cmd.is_empty() {
        println!(
            "\n  {}\n",
            R::yellow(r#"No previous command. Try lx-en --fix "tar -xzf foo""#)
        );
        return;
    }
    let tips = P::diagnose_command_failure(&last_cmd, exit_code);
    R::render_fix_card(&last_cmd, exit_code, &tips);
    explain_command_line(&last_cmd, bundle, true, false);
}

fn search_entries(query: &str, bundle: &mut RuntimeBundle, inline: bool) {
    let q_low = query.trim().to_ascii_lowercase();
    let mut syn_targets = BTreeSet::new();
    for (syn_k, targets) in &bundle.synonyms {
        let sk_low = syn_k.to_ascii_lowercase();
        if sk_low.contains(&q_low) || q_low.contains(&sk_low) {
            for t in targets {
                syn_targets.insert(t.clone());
            }
        }
    }

    let mut scored: Vec<(i32, String)> = Vec::new();
    for (cmd_name, info) in &bundle.commands {
        let mut score = 0i32;
        if syn_targets.contains(cmd_name) {
            score += 120;
        }
        let zh_low = info.desc.to_ascii_lowercase();
        let ety_low = info.etymology.to_ascii_lowercase();
        let hist_low = info.history.as_deref().unwrap_or("").to_ascii_lowercase();
        let ex_low: String = info
            .examples
            .iter()
            .map(|(c, d)| format!("{c} {d} "))
            .collect::<String>()
            .to_ascii_lowercase();
        if zh_low.contains(&q_low) {
            score += 80;
        }
        if cmd_name.to_ascii_lowercase().contains(&q_low) {
            score += 70;
        }
        if ex_low.contains(&q_low) {
            score += 45;
        }
        if hist_low.contains(&q_low) || ety_low.contains(&q_low) {
            score += 25;
        }
        if score == 0 {
            let corpus = format!("{zh_low}{ex_low}");
            let words: Vec<_> = q_low.split_whitespace().collect();
            if !words.is_empty() && words.iter().all(|w| corpus.contains(w)) {
                score = 20;
            }
        }
        if score > 0 {
            scored.push((score, cmd_name.clone()));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.truncate(6);

    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!("  {} {}", R::yellow("Search"), R::bold(query));
    println!(" {}", R::dim(&format!("├{rule}┤")));
    if scored.is_empty() {
        println!(
            "  {}",
            R::dim("No matches. Try a different keyword or add a command with lx-en --add.")
        );
        println!(" {}\n", R::cyan(&format!("╰{rule}╯")));
        return;
    }
    for (idx, (_, name)) in scored.iter().enumerate() {
        let info = &bundle.commands[name];
        println!(
            "  {} {:<18} {}  —  {}",
            R::green(&format!("[{}]", idx + 1)),
            R::bold(&R::cyan(name)),
            R::highlight_etymology(&info.etymology),
            info.desc
        );
        if let Some((c, d)) = info.examples.first() {
            println!(
                "       {} {c}  {}",
                R::dim("Example"),
                if d.is_empty() {
                    String::new()
                } else {
                    R::dim(&format!("# {d}"))
                }
            );
        }
    }
    println!(" {}", R::cyan(&format!("╰{rule}╯")));

    if !inline && io::stdin().is_terminal() && io::stdout().is_terminal() {
        if let Some(pick) = prompt_line(&R::dim(&format!(
            "  Enter a number [1-{}] for details or press Enter to skip > ",
            scored.len()
        ))) {
            if let Ok(n) = pick.parse::<usize>() {
                if n >= 1 && n <= scored.len() {
                    let chosen = scored[n - 1].1.clone();
                    explain_command_line(&chosen, bundle, false, true);
                    return;
                }
            }
        }
    }
    println!();
}

fn handle_prefix_match(prefix: &str, bundle: &RuntimeBundle) -> bool {
    let p_low = prefix.to_ascii_lowercase();
    let matches: Vec<&String> = bundle
        .commands
        .keys()
        .filter(|k| k.to_ascii_lowercase().starts_with(&p_low))
        .collect();
    if matches.is_empty() {
        return false;
    }
    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!(
        "  {} {}  {}",
        R::yellow("Suggestions"),
        R::bold(prefix),
        R::dim(&format!("({} matches)", matches.len()))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    for name in matches.iter().take(8) {
        let info = &bundle.commands[*name];
        println!(
            "  {:<18} {}  —  {}",
            R::bold(&R::cyan(name)),
            R::highlight_etymology(&info.etymology),
            info.desc
        );
    }
    println!(" {}\n", R::cyan(&format!("╰{rule}╯")));
    true
}

fn explain_command_line(raw_line: &str, bundle: &mut RuntimeBundle, inline: bool, record_nb: bool) {
    let line = raw_line.trim();
    if reference::show(line) { return; }
    if line.is_empty() {
        return;
    }

    if let Some(op_items) = SS::lookup_standalone_operator(line) {
        println!();
        R::render_shell_syntax_card(&op_items);
        println!();
        return;
    }

    if line.starts_with("--search ") {
        search_entries(line[9..].trim(), bundle, inline);
        return;
    }

    let syntax_items = SS::detect_shell_syntax(line);
    let segments = P::split_pipeline_segments(line);
    let danger_alerts = P::detect_danger(line, &bundle.danger_patterns);

    if segments.len() > 1 {
        println!(
            "\n  {} {}",
            R::yellow(&format!("Compound command ({} parts)", segments.len())),
            R::dim(line)
        );
    }

    let mut rendered_any = false;
    for seg in &segments {
        let mut tokens = P::safe_tokenize(seg);
        if tokens.is_empty() {
            continue;
        }
        let mut wrapper_notes = Vec::new();
        while let Some(first) = tokens.first() {
            if tokens.len() > 1
                && !tokens[1].starts_with('-')
                && matches!(first.as_str(), "sudo" | "command" | "env" | "nohup")
            {
                wrapper_notes.push(tokens.remove(0));
            } else {
                break;
            }
        }
        if tokens.is_empty() {
            continue;
        }
        let cmd_name = tokens.remove(0);
        let rest = tokens;

        let (resolved_name, maybe_info, mut alias_note) =
            P::resolve_command_info(&cmd_name, &bundle.commands, &bundle.aliases);
        if !wrapper_notes.is_empty() {
            let prefix = wrapper_notes.join(", ");
            if alias_note.is_empty() {
                alias_note = prefix;
            } else {
                alias_note = format!("{prefix} → {alias_note}");
            }
        }

        if maybe_info.is_none()
            && segments.len() == 1
            && rest.is_empty()
            && handle_prefix_match(&cmd_name, bundle)
        {
            rendered_any = true;
            break;
        }

        let mut source_badge = "[offline]";
        if bundle.project_keys.contains(&resolved_name) {
            source_badge = "[project]";
        } else if bundle.custom_keys.contains(&resolved_name) {
            source_badge = "[custom]";
        }

        let mut ai_owned: Option<CmdEntry> = None;
        if maybe_info.is_none() && !inline && env::var("LX_EN_AI").as_deref() == Ok("1") {
            if let Some(ai_val) = P::ai_fetch_command_entry(&cmd_name, &mut bundle.cache) {
                ai_owned = Some(CmdEntry::from_json(&ai_val, &cmd_name));
                source_badge = "[AI cache]";
            }
        }

        let info_ref = match maybe_info.or(ai_owned.as_ref()) {
            Some(r) => r,
            None => {
                let bar_w = R::term_bar_width();
                let rule = "─".repeat(bar_w);
                println!("\n {}", R::cyan(&format!("╭{rule}╮")));
                println!(
                    "  {}  —  {}",
                    R::bold(&R::yellow(&cmd_name)),
                    R::dim(&format!(
                        "Unknown command. Try lx-en --add {cmd_name} or lx-en --add {cmd_name} --ai"
                    ))
                );
                println!(" {}", R::cyan(&format!("╰{rule}╯")));
                rendered_any = true;
                continue;
            }
        };

        let contextual = reference::contextual(&resolved_name, &rest, info_ref);
        let info_ref = contextual.as_ref();
        let (flag_items, subcmds, _) =
            P::expand_tokens_to_flags(&resolved_name, &rest, info_ref, &bundle.common_flags);
        let alerts: &[String] = if !rendered_any { &danger_alerts } else { &[] };
        R::render_command_card(
            &resolved_name,
            info_ref,
            &flag_items,
            &subcmds,
            alerts,
            source_badge,
            segments.len() > 1,
            &alias_note,
            &bundle.case_rules,
        );
        if record_nb && !inline {
            S::record_to_notebook(&resolved_name, line, &info_ref.etymology, &info_ref.desc);
        }
        rendered_any = true;
    }

    if !syntax_items.is_empty() {
        println!();
        R::render_shell_syntax_card(&syntax_items);
    }
    if rendered_any || !syntax_items.is_empty() {
        println!();
    }
}

fn print_help() {
    let hk_label = HK::format_hotkeys_label(&HK::get_current_hotkeys());
    let total_cmds = S::list_all_packs()
        .iter()
        .filter(|p| p.enabled)
        .map(|p| p.commands)
        .sum::<usize>();
    println!(
        r#"
{} {} — Understand the letters behind {} commands

{}
  lx-en --abbr PID / lx-en --dir /usr    Expand a term or explain a path
  lx-en --error 'Permission denied'       Diagnose a message
  lx-en docker compose down -v            Interpret flags by subcommand
  lx-en tar -xzvf                    Explain combined flags
  lx-en 'ps aux | grep nginx 2>&1'   Follow pipes and redirections
  lx-en '2>&1'                       Look up one shell operator
  lx-en --search disk usage          Find commands by topic
  {}              Explain the line you are typing

{}
  lx-en --last                       Explain the previous command
  lx-en --save-last [--local]        Save it for later
  lx-en --fix                        Diagnose the last exit status

{}
  lx-en --add <cmd> [--en expansion] [--desc description] [--local] [--ai]
  lx-en --edit <cmd> / --del <cmd>   Edit or delete a custom entry
  lx-en --custom                     List personal and project entries
  lx-en --export <file> / --import <file>
  lx-en --packs [enable|disable <name>]

{}
  lx-en -b / --book                  List frequent lookups
  lx-en -q / --quiz                  Review a flashcard
  lx-en --clear-book                 Clear the notebook
  lx-en --hotkey [keys|show|reset]   Configure shortcuts
  lx-en init zsh / lx-en init bash      Print shell integration
"#,
        R::bold(&R::cyan("Easy Terminal (lx-en)")),
        R::dim(&format!("v{VERSION}")),
        total_cmds,
        R::yellow("Look up commands"),
        R::cyan(&hk_label),
        R::yellow("History and troubleshooting"),
        R::yellow("Manage entries and packs"),
        R::yellow("Study and shell integration"),
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return;
    }
    if args[0] == "-v" || args[0] == "--version" {
        println!("easy-terminal (lx-en) {VERSION} (rust)");
        return;
    }

    if args[0] == "--search" && args.len() == 1 {
        eprintln!("Usage: lx-en --search <topic>");
        std::process::exit(2);
    }
    let cmd = args[0].as_str();
    match cmd {
        "init" => {
            let shell = args
                .get(1)
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if shell == "zsh" {
                print!("{}", SI::generate_zsh_init(None));
                return;
            }
            if shell == "bash" {
                print!("{}", SI::generate_bash_init(None));
                return;
            }
            eprintln!("Usage: lx-en init zsh or lx-en init bash");
            std::process::exit(1);
        }
        "--hotkey" | "-k" | "--bind" => {
            HK::handle_hotkey_command(&args[1..]);
            return;
        }
        "--packs" => {
            handle_packs(&args[1..]);
            return;
        }
        "--export" if args.len() >= 2 => {
            handle_export_import("export", &args[1]);
            return;
        }
        "--import" if args.len() >= 2 => {
            handle_export_import("import", &args[1]);
            return;
        }
        "--add" => {
            handle_add_custom(&args[1..]);
            return;
        }
        "--del" if args.len() >= 2 => {
            handle_del_custom(&args[1]);
            return;
        }
        "--save-last" | "--prev" => {
            handle_save_last(&args[1..]);
            return;
        }
        "--clear-book" => {
            let _ = S::save_json(&S::notebook_file(), &Value::empty_object());
            println!("\n  {}\n", R::green("Notebook cleared."));
            return;
        }
        _ => {}
    }

    let mut bundle = S::load_runtime_bundle(true);
    match cmd {
        "--custom" => {
            handle_list_custom(&bundle);
        }
        "--edit" if args.len() >= 2 => {
            handle_edit_custom(&args[1], &bundle);
        }
        "-b" | "--book" => {
            show_notebook();
        }
        "-q" | "--quiz" => {
            run_quiz(&bundle);
        }
        "--last" => {
            let (last_cmd, _) = S::read_last_history_command();
            if last_cmd.is_empty() {
                println!("\n  {}\n", R::yellow("No previous shell command."));
                return;
            }
            println!("\n  {} {}", R::dim("Previous command"), R::bold(&last_cmd));
            explain_command_line(&last_cmd, &mut bundle, false, true);
        }
        "--fix" => {
            handle_fix(&args[1..], &mut bundle);
        }
        "--inline" => {
            let raw_line = args[1..].join(" ");
            if raw_line.trim().is_empty() {
                print_help();
                return;
            }
            explain_command_line(&raw_line, &mut bundle, true, false);
        }
        _ => {
            let raw_line = args.join(" ");
            explain_command_line(&raw_line, &mut bundle, false, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_five_packs_loaded() {
        let bundle = S::load_runtime_bundle(false);
        assert!(
            bundle.commands.len() >= 300,
            "got {}",
            bundle.commands.len()
        );
        for expected in [
            "tar",
            "git",
            "kubectl",
            "virsh",
            "cargo",
            "ffmpeg",
            "psql",
            "redis-cli",
            "ollama",
        ] {
            assert!(bundle.commands.contains_key(expected), "missing {expected}");
        }
    }

    #[test]
    fn test_shell_syntax() {
        assert_eq!(
            SS::lookup_standalone_operator("2>&1").unwrap()[0].category,
            "Redirection"
        );
        assert_eq!(
            SS::lookup_standalone_operator("&&").unwrap()[0].category,
            "Control"
        );
        assert!(SS::lookup_standalone_operator("${PORT:-8080}").is_some());
        assert!(SS::detect_shell_syntax("echo 'a | b && c'").is_empty());
        let toks: Vec<String> =
            SS::detect_shell_syntax("ps aux | grep nginx 2>&1 >> /tmp/a.log && echo $?")
                .into_iter()
                .map(|x| x.token)
                .collect();
        for t in ["|", "2>&1", ">>", "&&", "$?"] {
            assert!(toks.contains(&t.to_string()), "missing {t} in {toks:?}");
        }
    }

    #[test]
    fn test_tar_and_chmod_and_danger() {
        let bundle = S::load_runtime_bundle(false);
        let (_, info, _) = P::resolve_command_info("tar", &bundle.commands, &bundle.aliases);
        let (flags, _, _) = P::expand_tokens_to_flags(
            "tar",
            &["-xzvf".to_string(), "a.tar.gz".to_string()],
            info.unwrap(),
            &bundle.common_flags,
        );
        let raw: Vec<String> = flags.into_iter().map(|f| f.raw).collect();
        assert_eq!(raw, vec!["-x", "-z", "-v", "-f"]);

        let mode = P::parse_chmod_mode("755").unwrap();
        assert!(mode.contains("rwx") && mode.contains("r-x"));

        assert!(!P::detect_danger("rm -rf /tmp/test", &bundle.danger_patterns).is_empty());
        assert!(!P::detect_danger(
            "virsh undefine vm1 --remove-all-storage",
            &bundle.danger_patterns
        )
        .is_empty());
        assert!(
            !P::detect_danger("git push --force origin main", &bundle.danger_patterns).is_empty()
        );
        assert!(P::detect_danger(
            "git push --force-with-lease origin main",
            &bundle.danger_patterns
        )
        .is_empty());
    }

    #[test]
    fn test_hotkeys_and_init() {
        assert!(HK::parse_hotkey_spec("ctrl+c").is_err());
        let (norm, zs, bs) = HK::parse_hotkey_spec("alt+k").unwrap();
        assert_eq!(norm, "alt+k");
        assert!(zs.contains(&r"\ek".to_string()));
        assert!(bs.contains(&r"\ek".to_string()));
        assert!(SI::generate_zsh_init(Some("/usr/local/bin/lx-en")).contains("noglob _lxen_run"));
        assert!(SI::generate_bash_init(Some("/usr/local/bin/lx-en"))
            .contains("_lxen_bash_capture_last"));
    }

    #[test]
    fn test_split_pipeline_respects_quotes() {
        let segs = P::split_pipeline_segments(r#"echo "a|b" | grep a && ls"#);
        assert_eq!(segs.len(), 3);
    }

    #[test]
    fn test_diagnose_127() {
        let tips = P::diagnose_command_failure("foo_missing --bar", Some(127));
        assert!(tips.iter().any(|t| t.contains("127")));
    }
}
