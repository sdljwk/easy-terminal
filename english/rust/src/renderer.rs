//! ANSI color helpers, CJK-aware wrapping, and inline rounded-box card renderers.

use std::collections::BTreeMap;
use std::env;
use std::io::IsTerminal;

use crate::parser::FlagItem;
use crate::shell_syntax::SyntaxItem;
use crate::store::CmdEntry;

pub fn use_color() -> bool {
    if env::var("LX_EN_FORCE_COLOR").ok().as_deref() == Some("1") {
        return true;
    }
    if env::var_os("NO_COLOR").is_some() {
        return false;
    }
    std::io::stdout().is_terminal()
}

pub fn colorize(code: &str, s: &str) -> String {
    if use_color() {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

pub fn bold(s: &str) -> String {
    colorize("1", s)
}
pub fn dim(s: &str) -> String {
    colorize("2", s)
}
pub fn cyan(s: &str) -> String {
    colorize("1;36", s)
}
pub fn yellow(s: &str) -> String {
    colorize("1;33", s)
}
pub fn green(s: &str) -> String {
    colorize("1;32", s)
}
pub fn blue(s: &str) -> String {
    colorize("1;34", s)
}
pub fn magenta(s: &str) -> String {
    colorize("1;35", s)
}
pub fn red(s: &str) -> String {
    colorize("1;31", s)
}
pub fn red_bg(s: &str) -> String {
    colorize("1;37;41", s)
}
pub fn white(s: &str) -> String {
    colorize("0;37", s)
}

pub fn highlight_etymology(ety: &str) -> String {
    if !use_color() {
        return ety.to_string();
    }
    let mut out = String::from("\x1b[1;37m");
    let mut chars = ety.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '[' {
            let mut inner = String::new();
            let mut closed = false;
            for n in chars.by_ref() {
                if n == ']' {
                    closed = true;
                    break;
                }
                inner.push(n);
            }
            if closed {
                out.push_str("\x1b[1;33m[");
                out.push_str(&inner);
                out.push_str("]\x1b[0m\x1b[1;37m");
            } else {
                out.push('[');
                out.push_str(&inner);
            }
        } else {
            out.push(ch);
        }
    }
    out.push_str("\x1b[0m");
    out
}

pub fn char_width(ch: char) -> usize {
    let cp = ch as u32;
    if cp == 0x200D || (0xFE00..=0xFE0F).contains(&cp) {
        return 0;
    }
    if (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0x303E).contains(&cp)
        || (0x3040..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x20000..=0x2FFFD).contains(&cp)
        || (0x30000..=0x3FFFD).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
    {
        2
    } else {
        1
    }
}

pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for n in chars.by_ref() {
                if ('@'..='~').contains(&n) {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn display_width(text: &str) -> usize {
    strip_ansi(text).chars().map(char_width).sum()
}

pub fn wrap_cjk(text: &str, max_width: usize, indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && display_width(&line) + 1 + display_width(word) > max_width {
                lines.push(line);
                line = indent.to_owned();
            }
            if !line.trim().is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines
}

pub fn term_bar_width() -> usize {
    let cols = env::var("COLUMNS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(88);
    cols.min(94).saturating_sub(4).max(48)
}

#[allow(clippy::too_many_arguments)]
pub fn render_command_card(
    cmd_name: &str,
    info: &CmdEntry,
    flag_items: &[FlagItem],
    subcmds: &[String],
    danger_alerts: &[String],
    source_badge: &str,
    compact: bool,
    alias_note: &str,
    case_rules: &BTreeMap<String, String>,
) {
    let bar_w = term_bar_width();
    let rule = "─".repeat(bar_w);
    let badge_str = if source_badge.is_empty() {
        String::new()
    } else {
        format!("   {}", dim(source_badge))
    };

    println!();
    println!(" {}", cyan(&format!("╭{rule}╮")));
    println!(
        "  {} {}  {}  {}{}",
        green("●"),
        bold(&cyan(cmd_name)),
        dim("—"),
        highlight_etymology(&info.etymology),
        badge_str
    );
    if !info.desc.is_empty() {
        for ln in wrap_cjk(&info.desc, bar_w.saturating_sub(4), "    ") {
            println!("    {}", yellow(&ln));
        }
    }
    if !alias_note.is_empty() {
        println!("    {} {}", magenta("↳ Alias for"), bold(alias_note));
    }

    if !danger_alerts.is_empty() {
        println!(" {}", red(&format!("├{rule}┤")));
        for alert in danger_alerts {
            for ln in wrap_cjk(alert, bar_w.saturating_sub(4), "       ") {
                println!("  {} {}", red_bg(" WARNING "), red(&ln));
            }
        }
    }

    if !subcmds.is_empty() {
        println!("    {} {}", dim("Arguments"), blue(&subcmds.join(" ")));
    }

    if !flag_items.is_empty() {
        println!(" {}", dim(&format!("├{rule}┤")));
        println!("  {}", cyan("Flag breakdown"));
        for item in flag_items {
            let tag = match item.kind.as_str() {
                "help" => format!(" {}", dim("[--help]")),
                "mode" => format!(" {}", yellow("[mode]")),
                "unknown" => format!(" {}", dim("[unknown]")),
                _ => String::new(),
            };
            let left_pad = 12usize.saturating_sub(display_width(&item.raw)).max(1);
            let line_text = if item.desc.is_empty() {
                highlight_etymology(&item.ety)
            } else {
                format!(
                    "{} {} {}",
                    highlight_etymology(&item.ety),
                    dim("—"),
                    item.desc
                )
            };
            let wrapped = wrap_cjk(
                &line_text,
                bar_w.saturating_sub(18).max(28),
                &" ".repeat(16),
            );
            println!(
                "    {}{}{}{}",
                green(&item.raw),
                " ".repeat(left_pad),
                wrapped[0],
                tag
            );
            for extra in &wrapped[1..] {
                println!("    {extra}");
            }
        }
    } else if !compact && !info.flag_order.is_empty() {
        println!(" {}", dim(&format!("├{rule}┤")));
        println!(
            "  {} {}",
            cyan("Common flags"),
            dim(&format!(
                "Try lx-en {cmd_name} with flags to see each letter explained"
            ))
        );
        for fk in info.flag_order.iter().take(6) {
            if let Some((ety_f, zh_f)) = info.flags.get(fk) {
                let left_pad = 10usize.saturating_sub(display_width(fk)).max(1);
                let line_text = if zh_f.is_empty() {
                    highlight_etymology(ety_f)
                } else {
                    format!("{} {} {}", highlight_etymology(ety_f), dim("—"), zh_f)
                };
                let wrapped = wrap_cjk(
                    &line_text,
                    bar_w.saturating_sub(16).max(28),
                    &" ".repeat(14),
                );
                println!("    {}{}{}", green(fk), " ".repeat(left_pad), wrapped[0]);
                for extra in &wrapped[1..] {
                    println!("    {extra}");
                }
            }
        }
    }

    if let Some(ref raw_tip) = info.case_tip {
        let resolved = case_rules
            .get(raw_tip)
            .map(|s| s.as_str())
            .unwrap_or(raw_tip);
        println!(" {}", dim(&format!("├{rule}┤")));
        println!("  {}", yellow("Case matters"));
        for ln in wrap_cjk(resolved, bar_w.saturating_sub(6), "    ") {
            println!("    {}", dim(&ln));
        }
    }

    if let Some(ref history) = info.history {
        if !history.is_empty() {
            println!(" {}", dim(&format!("├{rule}┤")));
            println!("  {}", yellow("Memory aid"));
            for ln in wrap_cjk(history, bar_w.saturating_sub(6), "    ") {
                println!("    {}", white(&ln));
            }
        }
    }

    if !info.examples.is_empty() && !compact {
        println!(" {}", dim(&format!("├{rule}┤")));
        println!("  {}", magenta("Examples"));
        for (cmd_ex, desc_ex) in info.examples.iter().take(3) {
            println!("    {} {}", green("$"), bold(&green(cmd_ex)));
            if !desc_ex.is_empty() {
                for ln in wrap_cjk(desc_ex, bar_w.saturating_sub(8), "      ") {
                    println!("      {}", white(&ln));
                }
            }
        }
    }

    println!(" {}", cyan(&format!("╰{rule}╯")));
}

pub fn render_shell_syntax_card(items: &[SyntaxItem]) {
    if items.is_empty() {
        return;
    }
    let bar_w = term_bar_width();
    let rule = "─".repeat(bar_w);
    println!(" {}", blue(&format!("╭{rule}╮")));
    println!("  {}", yellow("Shell operators and redirection"));
    println!(" {}", dim(&format!("├{rule}┤")));
    for item in items {
        let pad = 14usize.saturating_sub(display_width(&item.token)).max(1);
        let body = format!("[{}] {} — {}", item.category, item.en, item.desc);
        let wrapped = wrap_cjk(&body, bar_w.saturating_sub(18).max(30), &" ".repeat(18));
        println!(
            "  {}{}{}",
            cyan(&item.token),
            " ".repeat(pad),
            white(&wrapped[0])
        );
        for extra in &wrapped[1..] {
            println!("  {}", white(extra));
        }
    }
    println!(" {}", blue(&format!("╰{rule}╯")));
}

pub fn render_fix_card(last_cmd: &str, exit_code: Option<i32>, tips: &[String]) {
    let bar_w = term_bar_width();
    let rule = "─".repeat(bar_w);
    let rc_label = match exit_code {
        Some(c) => format!("exit {c}"),
        None => "exit status unknown".to_string(),
    };
    println!();
    println!(" {}", yellow(&format!("╭{rule}╮")));
    println!(
        "  {}  {}  {}",
        yellow("Troubleshooting"),
        dim(&format!("({rc_label})")),
        bold(last_cmd)
    );
    println!(" {}", dim(&format!("├{rule}┤")));
    for tip in tips {
        for ln in wrap_cjk(tip, bar_w.saturating_sub(4), "     ") {
            println!("  {} {ln}", green("▸"));
        }
    }
    println!(" {}", yellow(&format!("╰{rule}╯")));
    println!();
}
