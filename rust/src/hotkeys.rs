//! Dynamic hotkey parser, config persistence, and live Zsh/Bash rebinding generator.

use std::fs;
use std::io::{self, BufRead, Write};

use crate::json::Value;
use crate::renderer as R;
use crate::store::{
    config_file, data_dir, hotkeys_sh_file, load_config, save_json, DEFAULT_HOTKEYS,
};

const PROTECTED_CTRL: &[(&str, &str)] = &[
    ("ctrl+c", "中断进程 (SIGINT)"),
    ("ctrl+d", "退出终端 / EOF"),
    ("ctrl+z", "挂起进程 (SIGTSTP)"),
    ("ctrl+m", "回车键 (Enter)"),
    ("ctrl+j", "换行键 (Line Feed)"),
    ("ctrl+h", "退格键 (Backspace)"),
    ("ctrl+i", "Tab 补全键"),
    ("ctrl+l", "清屏快捷键"),
    ("ctrl+u", "清空光标前整行"),
    ("ctrl+w", "删除前一个单词"),
    ("ctrl+r", "历史命令反向搜索"),
    ("ctrl+a", "跳至行首"),
    ("ctrl+e", "跳至行尾"),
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
    let s = spec.trim().to_ascii_lowercase().replace(' ', "").replace('-', "+");
    if s.is_empty() {
        return Err("快捷键不能为空".to_string());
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
                                "`{}` 是终端核心保留键（用于{}），请换用其他按键（如 ctrl+g / ctrl+o / ctrl+x / alt+k / f2）",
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
    Err(format!(
        "无法识别快捷键格式 `{spec}`。支持格式示例：alt+h、alt+k、alt+/、ctrl+g、ctrl+o、ctrl+x、f2（多键用逗号隔开）"
    ))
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
        "# Auto-generated by `lx --hotkey`. Do not edit manually.".to_string(),
        r#"if [ -n "${ZSH_VERSION:-}" ]; then"#.to_string(),
        r#"  if [ -n "${_LX_ZSH_BOUND_KEYS:-}" ]; then"#.to_string(),
        r#"    for _k in ${(z)_LX_ZSH_BOUND_KEYS}; do bindkey -r "$_k" 2>/dev/null || true; done"#.to_string(),
        "  fi".to_string(),
    ];
    for zs in &zsh_all {
        lines.push(format!("  bindkey '{zs}' _lx_zle_explain"));
    }
    lines.push(format!("  _LX_ZSH_BOUND_KEYS='{}'", zsh_all.join(" ")));
    lines.push(r#"elif [ -n "${BASH_VERSION:-}" ]; then"#.to_string());
    lines.push(r#"  case "$-" in *i*)"#.to_string());
    lines.push(r#"    if [ -n "${_LX_BASH_BOUND_KEYS:-}" ]; then"#.to_string());
    lines.push(r#"      for _k in $_LX_BASH_BOUND_KEYS; do bind -r "$_k" 2>/dev/null || true; done"#.to_string());
    lines.push("    fi".to_string());
    for bs in &bash_all {
        lines.push(format!(r#"    bind -x '"{bs}": _lx_bash_explain'"#));
    }
    lines.push(format!("    _LX_BASH_BOUND_KEYS='{}'", bash_all.join(" ")));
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
                R::yellow("⌨️  当前生效的即时提示快捷键:"),
                R::bold(&R::cyan(&format_hotkeys_label(&cur)))
            );
            println!(
                "  {}\n",
                R::dim("修改示例: lx --hotkey alt+k   或组合: lx --hotkey alt+h,ctrl+g   恢复默认: lx --hotkey reset")
            );
            return;
        }
        if low == "reset" {
            let defaults: Vec<String> = DEFAULT_HOTKEYS.iter().map(|s| s.to_string()).collect();
            if let Ok(norm) = write_hotkeys_shell_script(&defaults) {
                println!(
                    "\n  {} {} {}\n",
                    R::green("✔ 已恢复默认快捷键:"),
                    R::bold(&R::cyan(&format_hotkeys_label(&norm))),
                    R::dim("(当前终端立即生效)")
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
                    R::green("✔ 快捷键已更新为:"),
                    R::bold(&R::cyan(&format_hotkeys_label(&norm))),
                    R::dim("(当前终端及新开窗口均已生效！)")
                );
            }
            Err(e) => {
                println!("\n  {} {e}\n", R::red("✘ 快捷键设置失败:"));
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
        R::yellow("⌨️  lx 快捷键配置中心"),
        R::dim("当前绑定:"),
        R::bold(&R::cyan(&format_hotkeys_label(&cur)))
    );
    println!(" {}", R::dim(&format!("├{rule}┤")));
    let presets: &[(&str, &[&str], &str)] = &[
        ("1", &["alt+h", "ctrl+g", "alt+/"], "Alt+H / Ctrl+G / Alt+/（推荐默认多键双保险）"),
        ("2", &["ctrl+g"], "仅 Ctrl+G（零冲突，所有终端/SSH/IDE 通吃）"),
        ("3", &["alt+k"], "仅 Alt+K（顺手右手键，无菜单冲突）"),
        ("4", &["alt+/"], "仅 Alt+/（紧邻问号键，语义直觉『?查词源』）"),
        ("5", &["ctrl+o"], "仅 Ctrl+O（左手顺手单键）"),
        ("6", &["f2"], "仅 F2 功能键（一键弹出词源卡片）"),
    ];
    for &(idx_s, _, desc) in presets {
        println!("   {} {desc}", R::green(&format!("{idx_s}.")));
    }
    println!(" {}", R::dim(&format!("├{rule}┤")));
    println!(
        "   也可直接输入任意自定义按键（如 {}、{}、{}，多键用逗号分隔）",
        R::bold("alt+e"),
        R::bold("ctrl+x"),
        R::bold("f1")
    );
    println!(" {}", R::cyan(&format!("╰{rule}╯")));

    print!("{}", R::bold("  请选择编号 [1-6] 或输入自定义快捷键 (回车取消) > "));
    let _ = io::stdout().flush();
    let mut choice = String::new();
    if io::stdin().lock().read_line(&mut choice).is_err() {
        return;
    }
    let choice = choice.trim();
    if choice.is_empty() {
        println!("{}", R::dim("  已取消修改。"));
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
            R::green("✔ 快捷键已更新为:"),
            R::bold(&R::cyan(&format_hotkeys_label(&norm))),
            R::dim("(当前终端立即生效！)")
        ),
        Err(e) => {
            println!("\n  {} {e}\n", R::red("✘ 设置失败:"));
            std::process::exit(1);
        }
    }
}
