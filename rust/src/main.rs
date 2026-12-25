//! Main CLI dispatcher for 简单终端 (easy-terminal / lx) — Rust native single binary.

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

fn is_cjk_query(text: &str) -> bool {
    text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn starts_with_ascii_cmd_and_space(text: &str) -> bool {
    let mut seen_word = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '/' | '-') {
            seen_word = true;
        } else if ch.is_ascii_whitespace() {
            return seen_word;
        } else {
            return false;
        }
    }
    false
}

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
            .unwrap_or_else(|| env::current_dir().unwrap_or_default().join(".lx.json"));
        let mut data = S::load_json(&target).unwrap_or_else(|| {
            let mut m = BTreeMap::new();
            m.insert("commands".to_string(), Value::empty_object());
            Value::Object(m)
        });
        if data.as_object().is_none() {
            data = Value::empty_object();
        }
        let has_commands_obj = data
            .get("commands")
            .and_then(|v| v.as_object())
            .is_some();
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
            println!("\n  {}\n", R::red("✘ core 为核心基础词包，不能禁用。"));
            std::process::exit(1);
        }
        S::set_pack_enabled(&name, action == "enable");
        let label = if action == "enable" { "已启用" } else { "已禁用" };
        println!("\n  {} {} {label}\n", R::green("✔ 词包"), R::bold(&name));
        return;
    }

    let items = S::list_all_packs();
    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!(
        "  {}  {}",
        R::yellow("📦 词包管理"),
        R::dim(&format!("(共 {} 个词包)", items.len()))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    for item in &items {
        let state = if item.enabled {
            R::green("启用")
        } else {
            R::dim("禁用")
        };
        let src = if item.source == "builtin" { "内置" } else { "用户" };
        println!(
            "  [{state}] {}  {}  — {} 命令 / {} 别名 / {} 预警",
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
        R::dim("切换示例: lx --packs disable cloud   |   lx --packs enable dev")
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
        R::yellow("🛠  自定义词库"),
        R::dim(&S::custom_dict_file().to_string_lossy())
    );
    if let Some(ref p) = bundle.project_path {
        println!(
            "  {} {} ({} 条)",
            R::magenta("📁 项目词库:"),
            p.to_string_lossy(),
            bundle.project_keys.len()
        );
    }
    println!(" {}", R::dim(&format!("├{rule}┤")));
    match custom.as_object() {
        Some(map) if !map.is_empty() => {
            for (k, v) in map {
                let zh = v.get_str("zh").unwrap_or("");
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
                    zh,
                    R::dim(&format!("({fc} 参数)"))
                );
            }
        }
        _ => {
            println!(
                "  {}",
                R::dim(r#"暂无自定义词条。示例: lx --add mytool --en "My Tool" --zh "自定义工具""#)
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
            R::red(r#"✘ 用法: lx --add <命令名> [--en 英文词源] [--zh 中文说明] [--flag "-a:all:全部"] [--example "命令::说明"] [--history 助记] [--local] [--ai]"#)
        );
        std::process::exit(1);
    }
    let cmd_name = &args[0];
    let rest = &args[1..];
    let mut en = String::new();
    let mut zh = String::new();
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
            "--zh" if i + 1 < rest.len() => {
                zh = rest[i + 1].clone();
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

    if use_ai && zh.is_empty() {
        let mut bundle = S::load_runtime_bundle(true);
        if let Some(ai_entry) = P::ai_fetch_command_entry(cmd_name, &mut bundle.cache) {
            let target = save_entry_to_target(cmd_name, ai_entry, local);
            println!(
                "\n  {} {} → {}\n",
                R::green("✔ 已通过 AI 生成并写入"),
                R::bold(cmd_name),
                R::dim(&target.to_string_lossy())
            );
            return;
        }
        println!(
            "\n  {}\n",
            R::red("✘ 本地 AI CLI 未返回有效词条，请改用参数或交互方式添加。")
        );
        std::process::exit(1);
    }

    if en.is_empty() && zh.is_empty() && raw_flags.is_empty() && examples.is_empty() && history.is_empty() {
        en = match prompt_line(&R::bold(&format!("  [{cmd_name}] 英文词源 (如 [M]y [T]ool): "))) {
            Some(s) => s,
            None => return,
        };
        zh = match prompt_line(&R::bold(&format!("  [{cmd_name}] 中文说明: "))) {
            Some(s) => s,
            None => return,
        };
        history = prompt_line(&R::dim(&format!(
            "  [{cmd_name}] 一句话助记/冷知识 (可选回车跳过): "
        )))
        .unwrap_or_default();
    }

    let mut entry = BTreeMap::new();
    entry.insert(
        "etymology".to_string(),
        Value::Str(if en.is_empty() { cmd_name.clone() } else { en }),
    );
    entry.insert(
        "zh".to_string(),
        Value::Str(if zh.is_empty() {
            "自定义命令".to_string()
        } else {
            zh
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
        R::green("✔ 已保存自定义词条"),
        R::bold(&R::cyan(cmd_name)),
        R::dim(&target.to_string_lossy())
    );
}

fn entry_to_json(e: &CmdEntry) -> Value {
    let mut m = BTreeMap::new();
    m.insert("etymology".to_string(), Value::Str(e.etymology.clone()));
    m.insert("zh".to_string(), Value::Str(e.zh.clone()));
    if let Some(ref h) = e.history {
        m.insert("history".to_string(), Value::Str(h.clone()));
    }
    if let Some(ref c) = e.case_tip {
        m.insert("case_tip".to_string(), Value::Str(c.clone()));
    }
    let mut f = BTreeMap::new();
    for (k, (en, zh)) in &e.flags {
        f.insert(
            k.clone(),
            Value::Array(vec![Value::Str(en.clone()), Value::Str(zh.clone())]),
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
            m.insert("zh".to_string(), Value::Str(String::new()));
            m.insert("flags".to_string(), Value::empty_object());
            m.insert("examples".to_string(), Value::Array(Vec::new()));
            m.insert("history".to_string(), Value::Str(String::new()));
            Value::Object(m)
        });
    let editor = env::var("VISUAL")
        .or_else(|_| env::var("EDITOR"))
        .unwrap_or_else(|_| "nano".to_string());
    let tmp = env::temp_dir().join(format!("lx_edit_{}.json", std::process::id()));
    if fs::write(&tmp, base.to_json_pretty()).is_err() {
        println!("\n  {}\n", R::red("✘ 创建临时文件失败。"));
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
                        R::green("✔ 已更新自定义词条"),
                        R::bold(&R::cyan(cmd_name))
                    );
                }
                Ok(_) => {
                    println!("\n  {}\n", R::red("✘ JSON 校验失败：根节点必须是对象"));
                    let _ = fs::remove_file(&tmp);
                    std::process::exit(1);
                }
                Err(e) => {
                    println!("\n  {} {e}\n", R::red("✘ JSON 校验失败，未保存:"));
                    let _ = fs::remove_file(&tmp);
                    std::process::exit(1);
                }
            }
        }
        _ => println!("\n  {}\n", R::red("✘ 编辑器异常退出，未保存。")),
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
        println!("\n  {} {cmd_name}\n", R::yellow("⚠ 自定义词库中不存在:"));
        return;
    }
    let _ = S::save_json(&S::custom_dict_file(), &custom);
    println!(
        "\n  {} {}\n",
        R::green("✔ 已删除自定义词条:"),
        R::bold(cmd_name)
    );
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
            "\n  {} {count} 条自定义词条 → {}\n",
            R::green("✔ 已导出"),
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
                "\n  {} {added} 条自定义词条 ← {}\n",
                R::green("✔ 已导入"),
                p.to_string_lossy()
            );
        }
        _ => {
            println!(
                "\n  {} {}\n",
                R::red("✘ 导入失败，文件不是有效 JSON 对象:"),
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
        R::yellow("📓 个人命令生词本"),
        R::dim(&format!("(共 {count} 条记录)"))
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
                let zh = info.get_str("zh").unwrap_or("");
                let last_seen = info.get_str("last_seen").unwrap_or("");
                println!(
                    "  {:<18} {:<12} {zh}  {}",
                    R::cyan(name),
                    R::yellow(&format!("{cnt}次")),
                    R::dim(last_seen)
                );
            }
        }
        _ => println!("  {}", R::dim("生词本还是空的，先查几条命令试试吧。")),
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
        println!("{}", R::dim("词库为空。"));
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    let cmd = &pool[nanos % pool.len()];
    let (ety, zh, history) = if let Some(info) = bundle.commands.get(cmd) {
        (info.etymology.clone(), info.zh.clone(), info.history.clone())
    } else if let Some(v) = book.get(cmd) {
        (
            v.get_str("etymology").unwrap_or(cmd).to_string(),
            v.get_str("zh").unwrap_or("").to_string(),
            None,
        )
    } else {
        (cmd.clone(), String::new(), None)
    };
    println!();
    println!(
        "  {} 命令 {} 的英文原词和含义是什么？",
        R::yellow("🎴 词源闪卡抽查:"),
        R::bold(&R::cyan(cmd))
    );
    if io::stdin().is_terminal() {
        if prompt_line(&R::dim("  (想好后按回车揭晓答案...) ")).is_none() {
            println!();
            return;
        }
    }
    println!(
        "  {} {}  —  {zh}",
        R::green("答案:"),
        R::highlight_etymology(&ety)
    );
    if let Some(h) = history {
        println!("  {} {h}", R::magenta("助记:"));
    }
    println!();
}

fn handle_save_last(args: &[String]) {
    let mut local = false;
    let mut cmd_override = String::new();
    let mut en = String::new();
    let mut zh = String::new();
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
            "--zh" if i + 1 < args.len() => {
                zh = args[i + 1].clone();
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
            R::red(r#"✘ 未获取到上一条 Shell 命令（先执行一条命令或直接传参数: lx --save-last "命令"）。"#)
        );
        std::process::exit(1);
    }
    let tokens = P::safe_tokenize(&last_cmd);
    let mut key = tokens
        .first()
        .cloned()
        .unwrap_or_else(|| last_cmd.split_whitespace().next().unwrap_or("cmd").to_string());
    if zh.is_empty() && io::stdin().is_terminal() {
        println!("\n  {} {}", R::cyan("上一条命令:"), R::bold(&last_cmd));
        if let Some(k_in) = prompt_line(&R::bold(&format!("  词条名称 (回车默认 {key}): "))) {
            if !k_in.is_empty() {
                key = k_in;
            }
        } else {
            return;
        }
        zh = prompt_line(&R::bold("  中文用途说明: ")).unwrap_or_default();
        en = prompt_line(&R::dim("  英文词源 (可选回车跳过): ")).unwrap_or_default();
        history = prompt_line(&R::dim("  助记提示 (可选回车跳过): ")).unwrap_or_default();
    }
    let mut entry = BTreeMap::new();
    entry.insert(
        "etymology".to_string(),
        Value::Str(if en.is_empty() { key.clone() } else { en }),
    );
    entry.insert(
        "zh".to_string(),
        Value::Str(if zh.is_empty() {
            format!("来自历史命令: {last_cmd}")
        } else {
            zh.clone()
        }),
    );
    entry.insert("flags".to_string(), Value::empty_object());
    entry.insert(
        "examples".to_string(),
        Value::Array(vec![Value::Array(vec![
            Value::Str(last_cmd),
            Value::Str(if zh.is_empty() {
                "历史收藏命令".to_string()
            } else {
                zh
            }),
        ])]),
    );
    if !history.is_empty() {
        entry.insert("history".to_string(), Value::Str(history));
    }
    let target = save_entry_to_target(&key, Value::Object(entry), local);
    println!(
        "\n  {} {} → {}\n",
        R::green("✔ 已收藏上一条命令到"),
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
            R::yellow(r#"⚠ 未检测到上一条命令，可直接传命令: lx --fix "tar -xzf foo""#)
        );
        return;
    }
    let tips = P::diagnose_command_failure(&last_cmd, exit_code);
    R::render_fix_card(&last_cmd, exit_code, &tips);
    explain_command_line(&last_cmd, bundle, true, false);
}

fn handle_chinese_search(query: &str, bundle: &mut RuntimeBundle, inline: bool) {
    let q_low = query.trim().to_ascii_lowercase();
    let mut syn_targets = BTreeSet::new();
    for (syn_k, targets) in &bundle.zh_synonyms {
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
        let zh_low = info.zh.to_ascii_lowercase();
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
            let hits = q_low
                .chars()
                .filter(|c| !c.is_whitespace() && corpus.contains(*c))
                .count();
            let q_len = q_low.chars().count();
            if hits >= q_len.min(2) && q_len > 0 {
                score = (hits as i32) * 10;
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
    println!("  {} {}", R::yellow("🔍 中文反查:"), R::bold(query));
    println!(" {}", R::dim(&format!("├{rule}┤")));
    if scored.is_empty() {
        println!(
            "  {}",
            R::dim("离线词库暂未匹配到相关命令。换个关键词试试，或用 `lx --add` 收录。")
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
            info.zh
        );
        if let Some((c, d)) = info.examples.first() {
            println!("       {} {c}  {}", R::dim("示例:"), R::dim(&format!("# {d}")));
        }
    }
    println!(" {}", R::cyan(&format!("╰{rule}╯")));

    if !inline && io::stdin().is_terminal() && io::stdout().is_terminal() {
        if let Some(pick) = prompt_line(&R::dim(&format!(
            "  输入编号 [1-{}] 查看完整词源拆解（回车跳过）> ",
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
        R::yellow("✨ 前缀联想:"),
        R::bold(prefix),
        R::dim(&format!("(共 {} 条匹配)", matches.len()))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    for name in matches.iter().take(8) {
        let info = &bundle.commands[*name];
        println!(
            "  {:<18} {}  —  {}",
            R::bold(&R::cyan(name)),
            R::highlight_etymology(&info.etymology),
            info.zh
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

    if is_cjk_query(line) && !starts_with_ascii_cmd_and_space(line) {
        handle_chinese_search(line, bundle, inline);
        return;
    }

    let syntax_items = SS::detect_shell_syntax(line);
    let segments = P::split_pipeline_segments(line);
    let danger_alerts = P::detect_danger(line, &bundle.danger_patterns);

    if segments.len() > 1 {
        println!(
            "\n  {} {}",
            R::yellow(&format!("⛓  复合命令共 {} 段:", segments.len())),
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
            if tokens.len() > 1 && !tokens[1].starts_with('-') && matches!(first.as_str(), "sudo" | "command" | "env" | "nohup") {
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

        if maybe_info.is_none() && segments.len() == 1 && rest.is_empty() && handle_prefix_match(&cmd_name, bundle) {
            rendered_any = true;
            break;
        }

        let mut source_badge = "[离线词库 · 0ms]";
        if bundle.project_keys.contains(&resolved_name) {
            source_badge = "[项目词库]";
        } else if bundle.custom_keys.contains(&resolved_name) {
            source_badge = "[自定义词库]";
        }

        let mut ai_owned: Option<CmdEntry> = None;
        if maybe_info.is_none() && !inline {
            if let Some(ai_val) = P::ai_fetch_command_entry(&cmd_name, &mut bundle.cache) {
                ai_owned = Some(CmdEntry::from_json(&ai_val, &cmd_name));
                source_badge = "[AI 缓存]";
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
                        "离线词库暂未收录，可用 `lx --add {cmd_name}` 添加或 `lx --add {cmd_name} --ai` 自动生成"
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
            S::record_to_notebook(&resolved_name, line, &info_ref.etymology, &info_ref.zh);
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
{} {} — Linux & 全栈命令英文词源助记终端助手（Rust 原生单二进制 · {} 命令）

{}
  lx --abbr PID / lx --dir /usr   查询缩写和目录来源
  lx --error 'Permission denied'   查看报错原因和排查方法
  lx docker compose down -v       按子命令解释参数
  lx tar -xzvf                    拆解命令与参数英文原词
  lx 'ps aux | grep nginx 2>&1'   同时拆解管道与 Shell 重定向符号
  lx '2>&1' / lx '&&' / lx '${{VAR:-x}}'   单独查询 Shell 符号含义
  lx 查端口占用 / lx 虚拟机         中文反查 + 内联编号快速展开
  {}              敲命令中途按快捷键即时弹出词源卡片

{}
  lx --last                       直接拆解上一条执行过的 Shell 命令
  lx --save-last [--local]        收藏上一条命令到个人词库（加 --local 存 .lx.json）
  lx --fix                        诊断上一条失败命令（退出码 + 排查建议）

{}
  lx --add <cmd> [--en/--zh/--flag/--example/--history/--local/--ai]
  lx --edit <cmd>                 用编辑器修改词条（自动校验 JSON）
  lx --del <cmd>                  删除自定义词条
  lx --custom                     查看自定义词库与当前项目 .lx.json
  lx --export <file> / --import <file>
  lx --packs [enable|disable <name>]   管理内置/用户 JSON 词包（共 12 个内置词包）

{}
  lx -b / --book                  查看个人命令生词本排行
  lx -q / --quiz                  词源闪卡随机抽查
  lx --clear-book                 清空生词本
  lx --hotkey [keys|show|reset]   修改即时提示快捷键（当前终端即时生效）
  lx init zsh / lx init bash      输出 Shell 内联集成脚本
"#,
        R::bold(&R::cyan("简单终端 (easy-terminal / lx)")),
        R::dim(&format!("v{VERSION}")),
        total_cmds,
        R::yellow("核心用法 (纯终端内联，无分屏):"),
        R::cyan(&hk_label),
        R::yellow("历史联动与排查:"),
        R::yellow("词库与词包管理:"),
        R::yellow("学习、快捷键与 Shell 集成:"),
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return;
    }
    if args[0] == "-v" || args[0] == "--version" {
        println!("easy-terminal (lx) {VERSION} (rust)");
        return;
    }

    let cmd = args[0].as_str();
    match cmd {
        "init" => {
            let shell = args.get(1).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            if shell == "zsh" {
                print!("{}", SI::generate_zsh_init(None));
                return;
            }
            if shell == "bash" {
                print!("{}", SI::generate_bash_init(None));
                return;
            }
            eprintln!("用法: lx init zsh  或  lx init bash");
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
            println!("\n  {}\n", R::green("✔ 已清空个人命令生词本。"));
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
                println!("\n  {}\n", R::yellow("⚠ 未检测到上一条 Shell 命令。"));
                return;
            }
            println!("\n  {} {}", R::dim("上一条命令:"), R::bold(&last_cmd));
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
        assert!(bundle.commands.len() >= 300, "got {}", bundle.commands.len());
        for expected in ["tar", "git", "kubectl", "virsh", "cargo", "ffmpeg", "psql", "redis-cli", "ollama"] {
            assert!(bundle.commands.contains_key(expected), "missing {expected}");
        }
    }

    #[test]
    fn test_shell_syntax() {
        assert_eq!(SS::lookup_standalone_operator("2>&1").unwrap()[0].category, "重定向");
        assert_eq!(SS::lookup_standalone_operator("&&").unwrap()[0].category, "控制");
        assert!(SS::lookup_standalone_operator("${PORT:-8080}").is_some());
        assert!(SS::detect_shell_syntax("echo 'a | b && c'").is_empty());
        let toks: Vec<String> = SS::detect_shell_syntax("ps aux | grep nginx 2>&1 >> /tmp/a.log && echo $?")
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
        assert!(!P::detect_danger("virsh undefine vm1 --remove-all-storage", &bundle.danger_patterns).is_empty());
        assert!(!P::detect_danger("git push --force origin main", &bundle.danger_patterns).is_empty());
        assert!(P::detect_danger("git push --force-with-lease origin main", &bundle.danger_patterns).is_empty());
    }

    #[test]
    fn test_hotkeys_and_init() {
        assert!(HK::parse_hotkey_spec("ctrl+c").is_err());
        let (norm, zs, bs) = HK::parse_hotkey_spec("alt+k").unwrap();
        assert_eq!(norm, "alt+k");
        assert!(zs.contains(&r"\ek".to_string()));
        assert!(bs.contains(&r"\ek".to_string()));
        assert!(SI::generate_zsh_init(Some("/usr/local/bin/lx")).contains("noglob _lx_run"));
        assert!(SI::generate_bash_init(Some("/usr/local/bin/lx")).contains("_lx_bash_capture_last"));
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
