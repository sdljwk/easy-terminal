//! Dynamic hotkey parser, config persistence, and live Zsh/Bash rebinding generator.

use std::fs;
use std::io::{self, BufRead, Write};

use crate::json::Value;
use crate::renderer as R;
use crate::store::{
    config_file, data_dir, hotkeys_sh_file, load_config, save_json, DEFAULT_HOTKEYS,
};

const PROTECTED_CTRL: &[(&str, &str)] = &[
    ("ctrl+c", "Interrupt (SIGINT)"),
    ("ctrl+d", "End of input (EOF)"),
    ("ctrl+z", "Suspend (SIGTSTP)"),
    ("ctrl+m", "Enter"),
    ("ctrl+j", "Line feed"),
    ("ctrl+h", "Backspace"),
    ("ctrl+i", "Tab completion"),
    ("ctrl+l", "Clear screen"),
    ("ctrl+u", "Erase to start of line"),
    ("ctrl+w", "Delete previous word"),
    ("ctrl+r", "Search history"),
    ("ctrl+a", "Start of line"),
    ("ctrl+e", "End of line"),
];

const FKEY_SEQUENCES: &[(&str, &[&str])] = &[
    ("f1", &[r"\eOP", r"\e[11~"]),
    ("f2", &[r"\eOQ", r"\e[12~"]),
    ("f3", &[r"\eOR", r"\e[13~"]),
    ("f4", &[r"\eOS", r"\e[14~"]),
    ("f5", &[r"\e[15~"]),
    ("f6", &[r"\e[17~"]),
    ("f7", &[r"\e[18~"]),
    ("f8", &[r"\e[19~"]),
    ("f9", &[r"\e[20~"]),
    ("f10", &[r"\e[21~"]),
    ("f11", &[r"\e[23~"]),
    ("f12", &[r"\e[24~"]),
];

pub fn parse_hotkey_spec(spec: &str) -> Result<(String, Vec<String>, Vec<String>), String> {
    let s = spec
        .trim()
        .to_ascii_lowercase()
        .replace(' ', "")
        .replace('-', "+");
    if s.is_empty() {
        return Err("Enter at least one key".to_string());
    }
    for &(fk, seqs) in FKEY_SEQUENCES {
        if s == fk {
            let v: Vec<String> = seqs.iter().map(|x| x.to_string()).collect();
            return Ok((fk.to_ascii_uppercase(), v.clone(), v));
        }
    }
    for prefix in ["alt+", "meta+", "opt+"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            if rest.len() == 1 {
                let ch = rest.chars().next().unwrap();
                if ch.is_ascii_alphanumeric() || "/.,;[]".contains(ch) {
                    let norm = format!("alt+{ch}");
                    let seqs = if ch.is_ascii_alphabetic() {
                        vec![
                            format!(r"\e{}", ch.to_ascii_lowercase()),
                            format!(r"\e{}", ch.to_ascii_uppercase()),
                        ]
                    } else {
                        vec![format!(r"\e{ch}")]
                    };
                    return Ok((norm, seqs.clone(), seqs));
                }
            }
        }
    }
    for prefix in ["ctrl+", "control+"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            if rest.len() == 1 {
                let ch = rest.chars().next().unwrap();
                if ch.is_ascii_lowercase() {
                    let norm = format!("ctrl+{ch}");
                    for &(pk, reason) in PROTECTED_CTRL {
                        if norm == pk {
                            return Err(format!(
                                "{} is reserved for {}. Try ctrl+g or alt+k.",
                                norm.to_ascii_uppercase(),
                                reason
                            ));
                        }
                    }
                    return Ok((
                        norm,
                        vec![format!("^{}", ch.to_ascii_uppercase())],
                        vec![format!(r"\C-{ch}")],
                    ));
                }
            }
        }
    }
    Err(format!("Unknown key {spec}. Try alt+h, ctrl+g or f2."))
}

pub fn get_current_hotkeys() -> Vec<String> {
    let cfg = load_config();
    if let Some(arr) = cfg.get("hotkeys").and_then(|v| v.as_array()) {
        let keys: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect();
        if !keys.is_empty() {
            return keys;
        }
    }
    DEFAULT_HOTKEYS.iter().map(|s| s.to_string()).collect()
}

pub fn format_hotkeys_label(keys: &[String]) -> String {
    keys.iter()
        .map(|k| {
            k.split('+')
                .map(|p| {
                    if p.len() > 1 {
                        let mut cs = p.chars();
                        match cs.next() {
                            Some(first) => first.to_ascii_uppercase().to_string() + cs.as_str(),
                            None => String::new(),
                        }
                    } else {
                        p.to_ascii_uppercase()
                    }
                })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

pub fn write_hotkeys_shell_script(list: &[String]) -> Result<Vec<String>, String> {
    let mut norm_names = Vec::new();
    let mut zsh_all = Vec::new();
    let mut bash_all = Vec::new();
    for item in list {
        let (norm, z_s, b_s) = parse_hotkey_spec(item)?;
        if !norm_names.contains(&norm) {
            norm_names.push(norm);
        }
        for z in z_s {
            if !zsh_all.contains(&z) {
                zsh_all.push(z);
            }
        }
        for b in b_s {
            if !bash_all.contains(&b) {
                bash_all.push(b);
            }
        }
    }

    let mut cfg = load_config();
    if let Some(obj) = cfg.as_object_mut() {
        obj.insert(
            "hotkeys".to_string(),
            Value::Array(norm_names.iter().cloned().map(Value::Str).collect()),
        );
    }
    let _ = save_json(&config_file(), &cfg);

    let mut lines = vec![
        "# Auto-generated by `lx-en --hotkey`. Do not edit manually.".to_string(),
        r#"if [ -n "${ZSH_VERSION:-}" ]; then"#.to_string(),
        r#"  if [ -n "${_LX_EN_ZSH_BOUND_KEYS:-}" ]; then"#.to_string(),
        r#"    for _k in ${(z)_LX_EN_ZSH_BOUND_KEYS}; do bindkey -r "$_k" 2>/dev/null || true; done"#.to_string(),
        "  fi".to_string(),
    ];
    for zs in &zsh_all {
        lines.push(format!("  bindkey '{zs}' _lxen_zle_explain"));
    }
    lines.push(format!("  _LX_EN_ZSH_BOUND_KEYS='{}'", zsh_all.join(" ")));
    lines.push(r#"elif [ -n "${BASH_VERSION:-}" ]; then"#.to_string());
    lines.push(r#"  case "$-" in *i*)"#.to_string());
    lines.push(r#"    if [ -n "${_LX_EN_BASH_BOUND_KEYS:-}" ]; then"#.to_string());
    lines.push(
        r#"      for _k in $_LX_EN_BASH_BOUND_KEYS; do bind -r "$_k" 2>/dev/null || true; done"#
            .to_string(),
    );
    lines.push("    fi".to_string());
    for bs in &bash_all {
        lines.push(format!(r#"    bind -x '"{bs}": _lxen_bash_explain'"#));
    }
    lines.push(format!(
        "    _LX_EN_BASH_BOUND_KEYS='{}'",
        bash_all.join(" ")
    ));
    lines.push("  ;; esac".to_string());
    lines.push("fi".to_string());

    let _ = fs::create_dir_all(data_dir());
    fs::write(hotkeys_sh_file(), lines.join("\n") + "\n")
        .map_err(|e| format!("write hotkeys.sh failed: {e}"))?;
    Ok(norm_names)
}

pub fn handle_hotkey_command(args: &[String]) {
    let cur = get_current_hotkeys();
    if let Some(first) = args.first() {
        let low = first.to_ascii_lowercase();
        if matches!(low.as_str(), "show" | "status" | "list") {
            println!(
                "\n  {} {}",
                R::yellow("Current shortcuts"),
                R::bold(&R::cyan(&format_hotkeys_label(&cur)))
            );
            println!(
                "  {}\n",
                R::dim("Try lx-en --hotkey alt+k or lx-en --hotkey alt+k,ctrl+g")
            );
            return;
        }
        if low == "reset" {
            let defaults: Vec<String> = DEFAULT_HOTKEYS.iter().map(|s| s.to_string()).collect();
            if let Ok(norm) = write_hotkeys_shell_script(&defaults) {
                println!(
                    "\n  {} {} {}\n",
                    R::green("Defaults restored"),
                    R::bold(&R::cyan(&format_hotkeys_label(&norm))),
                    R::dim("Active in the integrated shell")
                );
            }
            return;
        }
        let raw_items: Vec<String> = args
            .iter()
            .flat_map(|chunk| chunk.split(','))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        match write_hotkeys_shell_script(&raw_items) {
            Ok(norm) => {
                println!(
                    "\n  {} {} {}\n",
                    R::green("Shortcuts updated"),
                    R::bold(&R::cyan(&format_hotkeys_label(&norm))),
                    R::dim("Reload the integration if needed")
                );
            }
            Err(e) => {
                println!("\n  {} {e}\n", R::red("Could not set shortcuts"));
                std::process::exit(1);
            }
        }
        return;
    }

    let bar_w = R::term_bar_width();
    let rule = "─".repeat(bar_w);
    println!();
    println!(" {}", R::cyan(&format!("╭{rule}╮")));
    println!(
        "  {}   {} {}",
        R::yellow("Keyboard shortcuts"),
        R::dim("Current bindings"),
        R::bold(&R::cyan(&format_hotkeys_label(&cur)))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    let presets: &[(&str, &[&str], &str)] = &[
        ("1", &["alt+h", "ctrl+g", "alt+/"], "Alt+H / Ctrl+G / Alt+/"),
        ("2", &["ctrl+g"], "Ctrl+G only"),
        ("3", &["alt+k"], "Alt+K (default)"),
        ("4", &["alt+/"], "Alt+/ only"),
        ("5", &["ctrl+o"], "Ctrl+O only"),
        ("6", &["f2"], "F2 only"),
    ];
    for &(idx_s, _, desc) in presets {
        println!("   {} {desc}", R::green(&format!("{idx_s}.")));
    }
    println!(" {}", R::dim(&format!("├{rule}┤")));
    println!(
        "   Custom keys include {}, {} and {}. Separate shortcuts with commas.",
        R::bold("alt+e"),
        R::bold("ctrl+x"),
        R::bold("f1")
    );
    println!(" {}", R::cyan(&format!("╰{rule}╯")));

    print!(
        "{}",
        R::bold("  Choose 1-6 or enter keys (Enter cancels) > ")
    );
    let _ = io::stdout().flush();
    let mut choice = String::new();
    if io::stdin().lock().read_line(&mut choice).is_err() {
        return;
    }
    let choice = choice.trim();
    if choice.is_empty() {
        println!("{}", R::dim("  Cancelled."));
        return;
    }
    let target_keys: Vec<String> = presets
        .iter()
        .find(|&&(k, _, _)| k == choice)
        .map(|&(_, v, _)| v.iter().map(|s| s.to_string()).collect())
        .unwrap_or_else(|| {
            choice
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        });
    match write_hotkeys_shell_script(&target_keys) {
        Ok(norm) => println!(
            "\n  {} {} {}\n",
            R::green("Shortcuts updated"),
            R::bold(&R::cyan(&format_hotkeys_label(&norm))),
            R::dim("Active in the integrated shell")
        ),
        Err(e) => {
            println!("\n  {} {e}\n", R::red("Update failed"));
            std::process::exit(1);
        }
    }
}
