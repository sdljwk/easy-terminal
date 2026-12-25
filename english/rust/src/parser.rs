//! Command tokenization, pipeline splitting, flag etymology expansion, danger detection & AI fallback.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::json::{self, Value};
use crate::store::{cache_file, home_dir, save_json, CmdEntry};

const SINGLE_DASH_WORD_CMDS: &[&str] = &["find", "java", "ffmpeg", "openssl", "tcpdump", "ip"];

#[derive(Debug, Clone)]
pub struct FlagItem {
    pub raw: String,
    pub ety: String,
    pub desc: String,
    pub kind: String,
}

pub fn parse_chmod_mode(mode_str: &str) -> Option<String> {
    if (mode_str.len() == 3 || mode_str.len() == 4)
        && mode_str.bytes().all(|b| (b'0'..=b'7').contains(&b))
    {
        let digits: Vec<u8> = mode_str[mode_str.len() - 3..].bytes().collect();
        let names = ["owner (u)", "group (g)", "others (o)"];
        let bit_desc = |d: u8| -> &'static str {
            match d {
                b'0' => "--- (none)",
                b'1' => "--x (execute)",
                b'2' => "-w- (write)",
                b'3' => "-wx (write and execute)",
                b'4' => "r-- (read)",
                b'5' => "r-x (read and execute)",
                b'6' => "rw- (read and write)",
                b'7' => "rwx (all permissions)",
                _ => "",
            }
        };
        let parts: Vec<String> = (0..3)
            .map(|i| format!("{}={}:{}", names[i], digits[i] as char, bit_desc(digits[i])))
            .collect();
        let mut prefix = String::new();
        if mode_str.len() == 4 && !mode_str.starts_with('0') {
            let sp = match mode_str.as_bytes()[0] {
                b'4' => "SUID(4)",
                b'2' => "SGID(2)",
                b'1' => "Sticky(1)",
                _ => "special bits",
            };
            prefix = format!("{sp} + ");
        }
        return Some(format!("{prefix}{}", parts.join(" | ")));
    }

    // Symbolic mode: [ugoa]*[+-=][rwxXst]+
    let bytes = mode_str.as_bytes();
    let op_pos = bytes
        .iter()
        .position(|&b| matches!(b, b'+' | b'-' | b'='))?;
    let who_raw = &mode_str[..op_pos];
    let op = bytes[op_pos] as char;
    let perms = &mode_str[op_pos + 1..];
    if perms.is_empty()
        || !who_raw
            .bytes()
            .all(|b| matches!(b, b'u' | b'g' | b'o' | b'a'))
        || !perms
            .bytes()
            .all(|b| matches!(b, b'r' | b'w' | b'x' | b'X' | b's' | b't'))
    {
        return None;
    }
    let who_src = if who_raw.is_empty() { "a" } else { who_raw };
    let who: Vec<&str> = who_src
        .chars()
        .map(|c| match c {
            'u' => "user",
            'g' => "group",
            'o' => "others",
            _ => "all",
        })
        .collect();
    let op_zh = match op {
        '+' => "add",
        '-' => "remove",
        _ => "set to",
    };
    let p_desc: Vec<&str> = perms
        .chars()
        .map(|c| match c {
            'r' => "read",
            'w' => "write",
            'x' => "execute",
            'X' => "conditional execute",
            's' => "SUID/SGID",
            _ => "sticky bit",
        })
        .collect();
    Some(format!("{} {op_zh} {}", who.join("+"), p_desc.join("+")))
}

fn find_in_path(cmd_name: &str) -> bool {
    if cmd_name.contains('/') {
        return PathBuf::from(cmd_name).is_file();
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            if dir.join(cmd_name).is_file() {
                return true;
            }
        }
    }
    false
}

fn probe_local_help_flags(
    cmd_name: &str,
    wanted_flags: &[String],
) -> BTreeMap<String, (String, String)> {
    let mut found = BTreeMap::new();
    if wanted_flags.is_empty() || !find_in_path(cmd_name) {
        return found;
    }
    let output = match Command::new(cmd_name)
        .env("LC_ALL", "C")
        .arg("--help")
        .output()
    {
        Ok(o) => o,
        Err(_) => return found,
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if combined.trim().is_empty() {
        return found;
    }
    for flag in wanted_flags.iter().take(6) {
        for line in combined.lines() {
            let trimmed = line.trim_start();
            let candidate = if trimmed.starts_with(flag.as_str()) {
                Some(&trimmed[flag.len()..])
            } else if trimmed.starts_with('-') {
                // Handle "-x, --long  description"
                if let Some(pos) = trimmed.find(", ") {
                    let after = &trimmed[pos + 2..];
                    after.strip_prefix(flag.as_str())
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(rest) = candidate {
                if rest.starts_with(' ') || rest.starts_with('\t') || rest.starts_with('=') {
                    let mut desc = rest.trim_start();
                    // Skip placeholder arg like FILE or =NUM if followed by 2+ spaces
                    if let Some(gap) = desc.find("  ") {
                        let first = desc[..gap].trim();
                        if !first.contains(' ')
                            && (first.starts_with('=')
                                || first.chars().all(|c| {
                                    c.is_ascii_uppercase() || c == '_' || c == '<' || c == '>'
                                }))
                        {
                            desc = desc[gap..].trim_start();
                        }
                    }
                    let mut desc_s = desc.to_string();
                    if desc_s.chars().count() > 72 {
                        let trunc: String = desc_s.chars().take(69).collect();
                        desc_s = format!("{trunc}...");
                    }
                    if !desc_s.is_empty() {
                        found.insert(flag.clone(), ("(local --help)".to_string(), desc_s));
                        break;
                    }
                }
            }
        }
    }
    found
}

fn is_identifier_word(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {
            chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
        }
        _ => false,
    }
}

pub fn expand_tokens_to_flags(
    cmd_name: &str,
    tokens: &[String],
    info: &CmdEntry,
    common_flags: &BTreeMap<String, (String, String)>,
) -> (Vec<FlagItem>, Vec<String>, Vec<String>) {
    let mut flag_items: Vec<FlagItem> = Vec::new();
    let mut subcmds: Vec<String> = Vec::new();
    let mut unknown_flags: Vec<String> = Vec::new();
    let mut seen_flags: HashSet<String> = HashSet::new();

    let lookup = |fl: &str| -> Option<(&str, &str, &'static str)> {
        if let Some((e, z)) = info.flags.get(fl) {
            Some((e.as_str(), z.as_str(), "exact"))
        } else if let Some((e, z)) = common_flags.get(fl) {
            Some((e.as_str(), z.as_str(), "common"))
        } else {
            None
        }
    };

    for (idx, tok) in tokens.iter().enumerate() {
        if tok == "--" {
            break;
        }
        if cmd_name == "chmod" && !tok.starts_with('-') {
            if let Some(parsed) = parse_chmod_mode(tok) {
                flag_items.push(FlagItem {
                    raw: tok.clone(),
                    ety: "mode".to_string(),
                    desc: parsed,
                    kind: "mode".to_string(),
                });
                continue;
            }
        }

        if tok.starts_with("--") && tok.len() > 2 {
            let fl_key = tok.split('=').next().unwrap_or(tok.as_str());
            if !seen_flags.insert(fl_key.to_string()) {
                continue;
            }
            if let Some((e, z, kind)) = lookup(fl_key) {
                flag_items.push(FlagItem {
                    raw: tok.clone(),
                    ety: e.to_string(),
                    desc: z.to_string(),
                    kind: kind.to_string(),
                });
            } else {
                unknown_flags.push(fl_key.to_string());
                flag_items.push(FlagItem {
                    raw: tok.clone(),
                    ety: "?".to_string(),
                    desc: "Not in the offline dictionary".to_string(),
                    kind: "unknown".to_string(),
                });
            }
            continue;
        }

        if tok.starts_with('-') && tok.len() > 1 && tok != "-" {
            if let Some((e, z)) = info.flags.get(tok.as_str()) {
                if seen_flags.insert(tok.clone()) {
                    flag_items.push(FlagItem {
                        raw: tok.clone(),
                        ety: e.clone(),
                        desc: z.clone(),
                        kind: "exact".to_string(),
                    });
                }
                continue;
            }
            if SINGLE_DASH_WORD_CMDS.contains(&cmd_name) && tok.len() > 2 {
                if seen_flags.insert(tok.clone()) {
                    if let Some((e, z, kind)) = lookup(tok) {
                        flag_items.push(FlagItem {
                            raw: tok.clone(),
                            ety: e.to_string(),
                            desc: z.to_string(),
                            kind: kind.to_string(),
                        });
                    } else {
                        unknown_flags.push(tok.clone());
                        flag_items.push(FlagItem {
                            raw: tok.clone(),
                            ety: "?".to_string(),
                            desc: "Not in the offline dictionary".to_string(),
                            kind: "unknown".to_string(),
                        });
                    }
                }
                continue;
            }

            // Combined short flags: -xzvf -> -x, -z, -v, -f
            for ch in tok[1..].chars() {
                let fl = format!("-{ch}");
                if !seen_flags.insert(fl.clone()) {
                    continue;
                }
                if let Some((e, z, kind)) = lookup(&fl) {
                    flag_items.push(FlagItem {
                        raw: fl,
                        ety: e.to_string(),
                        desc: z.to_string(),
                        kind: kind.to_string(),
                    });
                } else {
                    unknown_flags.push(fl.clone());
                    flag_items.push(FlagItem {
                        raw: fl,
                        ety: "?".to_string(),
                        desc: "Not in the offline dictionary".to_string(),
                        kind: "unknown".to_string(),
                    });
                }
            }
            continue;
        }

        // Subcommand candidate (first 3 bare identifier words)
        if idx < 3 && is_identifier_word(tok) {
            if let Some((e, z)) = info.flags.get(tok.as_str()) {
                if seen_flags.insert(tok.clone()) {
                    flag_items.push(FlagItem {
                        raw: tok.clone(),
                        ety: e.clone(),
                        desc: z.clone(),
                        kind: "sub".to_string(),
                    });
                }
            } else if !subcmds.contains(tok) {
                subcmds.push(tok.clone());
            }
        }
    }

    if !unknown_flags.is_empty() && std::env::var("LX_EN_PROBE_HELP").as_deref() == Ok("1") {
        let probed = probe_local_help_flags(cmd_name, &unknown_flags);
        if !probed.is_empty() {
            let mut still_unknown = Vec::new();
            for item in &mut flag_items {
                let key = item.raw.split('=').next().unwrap_or(&item.raw).to_string();
                if item.kind == "unknown" {
                    if let Some((e, z)) = probed.get(&key) {
                        item.ety = e.clone();
                        item.desc = z.clone();
                        item.kind = "help".to_string();
                    } else {
                        still_unknown.push(key);
                    }
                }
            }
            unknown_flags = still_unknown;
        }
    }

    (flag_items, subcmds, unknown_flags)
}

fn has_word(hay: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = hay[from..].find(word) {
        let s = from + rel;
        let e = s + word.len();
        let left_ok = s == 0
            || !hay.as_bytes()[s - 1].is_ascii_alphanumeric() && hay.as_bytes()[s - 1] != b'_';
        let right_ok = e == hay.len()
            || !hay.as_bytes()[e].is_ascii_alphanumeric() && hay.as_bytes()[e] != b'_';
        if left_ok && right_ok {
            return true;
        }
        from = s + 1;
    }
    false
}

/// Fast zero-dependency danger detector covering all built-in pack patterns + custom patterns.
pub fn detect_danger(raw_line: &str, danger_patterns: &[(String, String)]) -> Vec<String> {
    let mut alerts = Vec::new();
    let push_unique = |list: &mut Vec<String>, msg: &str| {
        if !list.iter().any(|x| x == msg) {
            list.push(msg.to_string());
        }
    };

    for (pat, msg) in danger_patterns {
        let matched = if pat.contains(r"\brm\b") {
            has_word(raw_line, "rm")
                && raw_line.split_whitespace().any(|tok| {
                    if tok.starts_with('-') && !tok.starts_with("--") {
                        tok.contains('r') && tok.contains('f')
                    } else {
                        false
                    }
                } || (raw_line.contains("--recursive") && raw_line.contains("--force")))
        } else if pat.contains("777") && pat.contains("chmod") {
            has_word(raw_line, "chmod") && has_word(raw_line, "777")
        } else if pat.contains("chmod") && pat.contains("-R") {
            has_word(raw_line, "chmod")
                && raw_line.contains("-R")
                && (raw_line.trim_end().ends_with(" /") || raw_line.contains(" /*"))
        } else if pat.contains("chown") && pat.contains("-R") {
            has_word(raw_line, "chown")
                && raw_line.contains("-R")
                && (raw_line.trim_end().ends_with(" /") || raw_line.contains(" /*"))
        } else if pat.contains(r"\bdd\b") {
            has_word(raw_line, "dd") && raw_line.contains("of=/dev/")
        } else if pat.contains("mkfs") {
            has_word(raw_line, "mkfs") || raw_line.contains("mkfs.")
        } else if pat.contains(r"\bkill\b") {
            has_word(raw_line, "kill") && (has_word(raw_line, "-9") || raw_line.contains("-KILL"))
        } else if pat.contains("/dev/sd") {
            raw_line.contains("> /dev/sd")
                || raw_line.contains(">/dev/sd")
                || raw_line.contains("> /dev/nvme")
                || raw_line.contains(">/dev/nvme")
        } else if pat.contains("terraform") && pat.contains("destroy") {
            has_word(raw_line, "terraform") && has_word(raw_line, "destroy")
        } else if pat.contains("kubectl") && pat.contains("delete") {
            has_word(raw_line, "kubectl")
                && has_word(raw_line, "delete")
                && (raw_line.contains("--all")
                    || raw_line.contains(" -A")
                    || has_word(raw_line, "namespace")
                    || has_word(raw_line, "ns")
                    || has_word(raw_line, "pv")
                    || has_word(raw_line, "pvc"))
        } else if pat.contains("docker") && pat.contains("prune") {
            has_word(raw_line, "docker")
                && raw_line.contains("system")
                && raw_line.contains("prune")
                && (raw_line.contains("-a")
                    || raw_line.contains("--all")
                    || raw_line.contains("--volumes"))
        } else if pat.contains("virsh") && pat.contains("undefine") {
            has_word(raw_line, "virsh")
                && has_word(raw_line, "undefine")
                && raw_line.contains("--remove-all-storage")
        } else if pat.contains("iptables") && pat.contains("flush") {
            (has_word(raw_line, "iptables") && raw_line.contains("-F"))
                || (has_word(raw_line, "nft") && raw_line.contains("flush ruleset"))
        } else if pat.contains("git") && pat.contains("push") && pat.contains("force") {
            has_word(raw_line, "git")
                && has_word(raw_line, "push")
                && (raw_line.contains(" -f")
                    || (raw_line.contains("--force") && !raw_line.contains("--force-with-lease")))
        } else if pat.contains("git") && pat.contains("reset") && pat.contains("hard") {
            has_word(raw_line, "git") && has_word(raw_line, "reset") && raw_line.contains("--hard")
        } else if pat.contains("git") && pat.contains("clean") {
            has_word(raw_line, "git") && has_word(raw_line, "clean") && raw_line.contains("-fd")
        } else if pat.contains("dropdb") {
            has_word(raw_line, "dropdb")
        } else if pat.contains("redis-cli") && pat.contains("FLUSH") {
            has_word(raw_line, "redis-cli")
                && (raw_line.contains("FLUSHALL") || raw_line.contains("FLUSHDB"))
        } else {
            // Simple literal substring fallback for user-added danger patterns
            raw_line.contains(pat.as_str())
        };
        if matched {
            push_unique(&mut alerts, msg);
        }
    }
    alerts
}

pub fn split_pipeline_segments(raw_line: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut buf = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let chars: Vec<char> = raw_line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if escaped {
            buf.push(ch);
            escaped = false;
            i += 1;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            buf.push(ch);
            escaped = true;
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            buf.push(ch);
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            buf.push(ch);
            i += 1;
            continue;
        }
        if i + 1 < chars.len() {
            let pair = (ch, chars[i + 1]);
            if matches!(pair, ('&', '&') | ('|', '|') | ('|', '&')) {
                let seg = buf.trim().to_string();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                buf.clear();
                i += 2;
                continue;
            }
        }
        if ch == '|' || ch == ';' {
            let seg = buf.trim().to_string();
            if !seg.is_empty() {
                segments.push(seg);
            }
            buf.clear();
            i += 1;
            continue;
        }
        buf.push(ch);
        i += 1;
    }
    let tail = buf.trim().to_string();
    if !tail.is_empty() {
        segments.push(tail);
    }
    segments
}

fn shlex_split(segment: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in segment.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            in_token = true;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            in_token = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
            in_token = true;
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            in_token = true;
            continue;
        }
        if ch.is_whitespace() {
            if in_token {
                tokens.push(std::mem::take(&mut cur));
                in_token = false;
            }
        } else {
            cur.push(ch);
            in_token = true;
        }
    }
    if in_token {
        tokens.push(cur);
    }
    tokens
}

pub fn safe_tokenize(segment: &str) -> Vec<String> {
    let tokens = shlex_split(segment);
    let mut cleaned = Vec::new();
    let mut skip_next = false;
    for tok in tokens {
        if skip_next {
            skip_next = false;
            continue;
        }
        if matches!(
            tok.as_str(),
            ">" | ">>" | "<" | "<<" | "<<<" | "2>" | "2>>" | "&>" | "&>>" | "1>" | "1>>"
        ) {
            skip_next = true;
            continue;
        }
        if matches!(
            tok.as_str(),
            "2>&1" | "1>&2" | ">&2" | "&>/dev/null" | "2>/dev/null" | ">/dev/null"
        ) {
            continue;
        }
        let stripped_fd = tok.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&');
        if (stripped_fd.starts_with('>') || stripped_fd.starts_with('<')) && stripped_fd.len() > 1 {
            continue;
        }
        cleaned.push(tok);
    }
    cleaned
}

pub fn resolve_command_info<'a>(
    cmd_name: &str,
    commands: &'a BTreeMap<String, CmdEntry>,
    aliases: &BTreeMap<String, String>,
) -> (String, Option<&'a CmdEntry>, String) {
    if let Some(entry) = commands.get(cmd_name) {
        return (cmd_name.to_string(), Some(entry), String::new());
    }
    if let Some(target) = aliases.get(cmd_name) {
        let base = target.split_whitespace().next().unwrap_or(cmd_name);
        if let Some(entry) = commands.get(base) {
            return (
                base.to_string(),
                Some(entry),
                format!("{cmd_name} → {target}"),
            );
        }
    }
    (cmd_name.to_string(), None, String::new())
}

pub fn diagnose_command_failure(cmd: &str, exit_code: Option<i32>) -> Vec<String> {
    let mut tips = Vec::new();
    let low = cmd.to_ascii_lowercase();
    match exit_code {
        Some(127) => {
            let bin_name = cmd.split_whitespace().next().unwrap_or("command");
            tips.push(format!(
                "Exit 127 (command not found). Check the spelling and try command -v {bin_name}."
            ));
        }
        Some(126) => {
            tips.push("Exit 126. Check execute permissions and mount options.".to_string());
        }
        Some(130) => {
            tips.push("Exit 130. Interrupted by SIGINT, often Ctrl+C.".to_string());
        }
        Some(137) => {
            tips.push(
                "Exit 137. Killed by SIGKILL. Check system logs for memory pressure.".to_string(),
            );
        }
        Some(143) => {
            tips.push("Exit 143. Received SIGTERM.".to_string());
        }
        _ => {}
    }
    if low.contains("permission denied") || exit_code == Some(126) {
        tips.push("Check ownership and permissions before using elevated privileges.".to_string());
    }
    if low.starts_with("docker ") && !matches!(exit_code, Some(0) | None) {
        tips.push("Check systemctl status docker and access to the daemon socket.".to_string());
    }
    if low.starts_with("virsh ") && !matches!(exit_code, Some(0) | None) {
        tips.push("Check libvirtd and the connection URI used by virsh.".to_string());
    }
    if low.starts_with("kubectl ") && !matches!(exit_code, Some(0) | None) {
        tips.push("Check kubectl config current-context and the namespace.".to_string());
    }
    if low.starts_with("git push") && !matches!(exit_code, Some(0) | None) {
        tips.push("Fetch and inspect remote changes before pushing again.".to_string());
    }
    if low.starts_with("rm ") && !low.contains("-r") && !matches!(exit_code, Some(0) | None) {
        tips.push(
            "Check the path and directory contents before removing anything recursively."
                .to_string(),
        );
    }
    if tips.is_empty() {
        if let Some(rc) = exit_code {
            if rc != 0 {
                tips.push(format!(
                    "Exit {rc}. Read the error message and check lx-en {cmd}."
                ));
            }
        }
    }
    tips
}

pub fn ai_fetch_command_entry(cmd_name: &str, cache: &mut Value) -> Option<Value> {
    let prompt = format!(
        "Explain {cmd_name} in English. Return only JSON like {{\"etymology\":\"[W]ord\",\"desc\":\"Purpose\",\"history\":\"Mnemonic\",\"flags\":{{\"-x\":[\"word\",\"meaning\"]}},\"examples\":[[\"command\",\"purpose\"]]}}"
    );
    let claude_real = home_dir().join(".local").join("bin").join("claude");
    let mut candidates: Vec<(String, Vec<String>)> = Vec::new();
    if claude_real.is_file() {
        candidates.push((
            claude_real.to_string_lossy().to_string(),
            vec!["-p".to_string(), prompt.clone()],
        ));
    } else if find_in_path("claude") {
        candidates.push(("claude".to_string(), vec!["-p".to_string(), prompt.clone()]));
    }
    if find_in_path("codex") {
        candidates.push((
            "codex".to_string(),
            vec!["exec".to_string(), prompt.clone()],
        ));
    }
    if find_in_path("ollama") {
        candidates.push((
            "ollama".to_string(),
            vec!["run".to_string(), "qwen2.5:7b".to_string(), prompt],
        ));
    }
    for (bin, args) in candidates {
        if let Ok(output) = Command::new(&bin).args(&args).output() {
            if !output.status.success() {
                continue;
            }
            let out = String::from_utf8_lossy(&output.stdout);
            if let (Some(start), Some(end)) = (out.find('{'), out.rfind('}')) {
                if end > start {
                    if let Ok(val) = json::parse(&out[start..=end]) {
                        if val.get_str("desc").is_some() {
                            if let Some(root) = cache.as_object_mut() {
                                let cmds = root
                                    .entry("commands".to_string())
                                    .or_insert_with(Value::empty_object);
                                if let Some(cm) = cmds.as_object_mut() {
                                    cm.insert(cmd_name.to_string(), val.clone());
                                }
                            }
                            let _ = save_json(&cache_file(), cache);
                            return Some(val);
                        }
                    }
                }
            }
        }
    }
    None
}
