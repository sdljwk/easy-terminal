//! Inline Shell operator, redirection, expansion, and history-variable explainer.

use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct SyntaxItem {
    pub token: String,
    pub category: String,
    pub en: String,
    pub desc: String,
}

pub const SHELL_OPERATORS: &[(&str, &str, &str, &str)] = &[
    (
        "!!",
        "History",
        "Previous Command",
        "Repeat the previous command",
    ),
    (
        "!$",
        "History",
        "Last Argument",
        "Last argument of the previous command",
    ),
    (
        "!^",
        "History",
        "First Argument",
        "First argument of the previous command",
    ),
    (
        "!*",
        "History",
        "All Arguments",
        "All arguments of the previous command",
    ),
    (
        "$?",
        "Variable",
        "Exit Status",
        "Exit status of the last command (zero means success)",
    ),
    (
        "$!",
        "Variable",
        "Last Background PID",
        "PID of the last background job",
    ),
    ("$$", "Variable", "Current Shell PID", "PID of the shell"),
    (
        "$#",
        "Variable",
        "Argument Count",
        "Number of positional arguments",
    ),
    (
        "$@",
        "Variable",
        "All Positional Params",
        "Preserve argument boundaries inside double quotes",
    ),
    (
        "$*",
        "Variable",
        "All Params as String",
        "Join arguments inside double quotes",
    ),
    (
        "&>/dev/null",
        "Redirection",
        "Silence All Output",
        "Discard both output streams",
    ),
    (
        "2>/dev/null",
        "Redirection",
        "Silence Stderr",
        "Discard standard error",
    ),
    (
        ">/dev/null",
        "Redirection",
        "Silence Stdout",
        "Discard standard output but keep errors",
    ),
    (
        "2>&1",
        "Redirection",
        "Merge Stderr to Stdout",
        "Send stderr (2) to the current destination of stdout (1)",
    ),
    (
        "1>&2",
        "Redirection",
        "Merge Stdout to Stderr",
        "Send stdout (1) to the current destination of stderr (2)",
    ),
    (
        ">&2",
        "Redirection",
        "Redirect to Stderr",
        "Send output to standard error",
    ),
    (
        "&>>",
        "Redirection",
        "Append Both Streams",
        "Append both streams to a file",
    ),
    (
        "&>",
        "Redirection",
        "Redirect Both Streams",
        "Overwrite a file with both streams",
    ),
    (
        "2>>",
        "Redirection",
        "Append Stderr",
        "Append errors to a file",
    ),
    (
        "2>",
        "Redirection",
        "Redirect Stderr",
        "Overwrite a file with errors",
    ),
    (
        "<<<",
        "Redirection",
        "Here-String",
        "Feed a string to standard input",
    ),
    (
        "<<-",
        "Redirection",
        "Here-Doc (Strip Tabs)",
        "Read a here-document, stripping leading tabs",
    ),
    (
        "<<",
        "Redirection",
        "Here-Document",
        "Read input until the delimiter",
    ),
    (
        ">>",
        "Redirection",
        "Append Stdout",
        "Append output to a file",
    ),
    (
        ">",
        "Redirection",
        "Overwrite Stdout",
        "Overwrite a file, discarding its previous contents",
    ),
    (
        "<",
        "Redirection",
        "Input Redirection",
        "Read standard input from a file",
    ),
    (
        "|&",
        "Pipeline",
        "Pipe Stdout+Stderr",
        "Pipe both stdout and stderr to the next command",
    ),
    (
        "||",
        "Control",
        "Logical OR",
        "Run the next command only on failure",
    ),
    (
        "&&",
        "Control",
        "Logical AND",
        "Run the next command only on success",
    ),
    (
        "|",
        "Pipeline",
        "Pipe",
        "Feed stdout to the next command as stdin",
    ),
    (
        ";",
        "Control",
        "Command Separator",
        "Run commands in sequence regardless of exit status",
    ),
    ("&", "Control", "Background Job", "Run in the background"),
];

fn match_param_expansion(s: &str) -> Option<(usize, SyntaxItem)> {
    // Match ${VAR:-default}, ${VAR:=default}, ${VAR:?msg}, ${VAR:+alt}, ${#VAR}
    let idx = s.find("${")?;
    let rest = &s[idx + 2..];
    let close = rest.find('}')?;
    let body = &rest[..close];
    let full_end = idx + 2 + close + 1;
    let tok = s[idx..full_end].to_string();

    if let Some(var) = body.strip_prefix('#') {
        if !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Some((
                full_end,
                SyntaxItem {
                    token: tok,
                    category: "Expansion".to_string(),
                    en: "String Length".to_string(),
                    desc: format!("Length of {var} in characters"),
                },
            ));
        }
    }
    for (op, en, zh_prefix, zh_mid) in [
        (":-", "Default Value", "If {v} is unset or empty, use ", ""),
        (
            ":=",
            "Assign Default",
            "If {v} is unset or empty, assign ",
            " and return it",
        ),
        (
            ":?",
            "Require Variable",
            "If {v} is unset or empty, report ",
            " and stop expansion",
        ),
        (
            ":+",
            "Alternate Value",
            "If {v} is set and nonempty, substitute ",
            "",
        ),
    ] {
        if let Some(pos) = body.find(op) {
            let var = &body[..pos];
            let val = &body[pos + op.len()..];
            if !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Some((
                    full_end,
                    SyntaxItem {
                        token: tok,
                        category: "Expansion".to_string(),
                        en: en.to_string(),
                        desc: format!("{}`{val}`{zh_mid}", zh_prefix.replace("{v}", var)),
                    },
                ));
            }
        }
    }
    None
}

fn match_subst_at(
    s: &str,
    prefix: &str,
    cat: &str,
    en: &str,
    desc: &str,
) -> Option<(usize, usize, SyntaxItem)> {
    let idx = s.find(prefix)?;
    let inner_start = idx + prefix.len();
    let close = s[inner_start..].find(')')?;
    let end = inner_start + close + 1;
    Some((
        idx,
        end,
        SyntaxItem {
            token: s[idx..end].to_string(),
            category: cat.to_string(),
            en: en.to_string(),
            desc: desc.to_string(),
        },
    ))
}

pub fn lookup_standalone_operator(raw: &str) -> Option<Vec<SyntaxItem>> {
    let s = raw.trim();
    for &(op, cat, en, desc) in SHELL_OPERATORS {
        if s == op {
            return Some(vec![SyntaxItem {
                token: op.to_string(),
                category: cat.to_string(),
                en: en.to_string(),
                desc: desc.to_string(),
            }]);
        }
    }
    if s.starts_with("${") && s.ends_with('}') {
        if let Some((end, item)) = match_param_expansion(s) {
            if end == s.len() {
                return Some(vec![item]);
            }
        }
    }
    for (prefix, cat, en, desc) in [
        (
            "$(",
            "Substitution",
            "Command Substitution",
            "Replace the expression with command output, stripping trailing newlines",
        ),
        (
            "<(",
            "Substitution",
            "Process Substitution (In)",
            "Expose command output as a readable path",
        ),
        (
            ">(",
            "Substitution",
            "Process Substitution (Out)",
            "Provide a writable path that feeds the command",
        ),
    ] {
        if s.starts_with(prefix) && s.ends_with(')') {
            if let Some((start, end, item)) = match_subst_at(s, prefix, cat, en, desc) {
                if start == 0 && end == s.len() {
                    return Some(vec![item]);
                }
            }
        }
    }
    None
}

fn strip_single_quoted(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_single = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            out.push(' ');
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            out.push(' ');
            escaped = true;
            continue;
        }
        if ch == '\'' {
            in_single = !in_single;
            out.push(' ');
            continue;
        }
        if in_single {
            for _ in 0..ch.len_utf8() {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn overlaps(occupied: &[(usize, usize)], start: usize, end: usize) -> bool {
    occupied.iter().any(|&(s, e)| !(end <= s || start >= e))
}

pub fn detect_shell_syntax(raw_line: &str) -> Vec<SyntaxItem> {
    if raw_line.trim().is_empty() {
        return Vec::new();
    }
    let cleaned = strip_single_quoted(raw_line);
    let mut hits: Vec<(usize, SyntaxItem)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut occupied: Vec<(usize, usize)> = Vec::new();

    // 1. Parameter expansions ${...}
    let mut scan = 0usize;
    while scan < cleaned.len() {
        if let Some(rel) = cleaned[scan..].find("${") {
            let abs = scan + rel;
            if let Some((rel_end, item)) = match_param_expansion(&cleaned[abs..]) {
                let end = abs + rel_end;
                let real_tok = raw_line.get(abs..end).unwrap_or(&item.token).to_string();
                if !overlaps(&occupied, abs, end) && seen.insert(real_tok.clone()) {
                    occupied.push((abs, end));
                    hits.push((
                        abs,
                        SyntaxItem {
                            token: real_tok,
                            ..item
                        },
                    ));
                }
                scan = end;
                continue;
            }
            scan = abs + 2;
        } else {
            break;
        }
    }

    // 2. Command & process substitutions
    for (prefix, cat, en, desc) in [
        (
            "$(",
            "Substitution",
            "Command Substitution",
            "Replace the expression with command output, stripping trailing newlines",
        ),
        (
            "<(",
            "Substitution",
            "Process Substitution (In)",
            "Expose command output as a readable path",
        ),
        (
            ">(",
            "Substitution",
            "Process Substitution (Out)",
            "Provide a writable path that feeds the command",
        ),
    ] {
        let mut s_pos = 0usize;
        while s_pos < cleaned.len() {
            if let Some((rel_start, rel_end, item)) =
                match_subst_at(&cleaned[s_pos..], prefix, cat, en, desc)
            {
                let start = s_pos + rel_start;
                let end = s_pos + rel_end;
                let real_tok = raw_line.get(start..end).unwrap_or(&item.token).to_string();
                if !overlaps(&occupied, start, end) && seen.insert(real_tok.clone()) {
                    occupied.push((start, end));
                    hits.push((
                        start,
                        SyntaxItem {
                            token: real_tok,
                            ..item
                        },
                    ));
                }
                s_pos = end;
            } else {
                break;
            }
        }
    }

    // 3. Fixed operators (longer-first)
    for &(op, cat, en, desc) in SHELL_OPERATORS {
        if seen.contains(op) {
            continue;
        }
        if op.len() == 1 {
            let bytes = cleaned.as_bytes();
            let target = op.as_bytes()[0];
            for (idx, &b) in bytes.iter().enumerate() {
                if b != target || overlaps(&occupied, idx, idx + 1) {
                    continue;
                }
                if op == "&" && idx > 0 && matches!(bytes[idx - 1], b'>' | b'<') {
                    continue;
                }
                if op == ">" && idx > 0 && matches!(bytes[idx - 1], b'-' | b'=') {
                    continue;
                }
                if op == "&" && idx + 1 < bytes.len() && !bytes[idx + 1].is_ascii_whitespace() {
                    continue;
                }
                seen.insert(op.to_string());
                occupied.push((idx, idx + 1));
                hits.push((
                    idx,
                    SyntaxItem {
                        token: op.to_string(),
                        category: cat.to_string(),
                        en: en.to_string(),
                        desc: desc.to_string(),
                    },
                ));
                break;
            }
        } else {
            let mut from = 0usize;
            while let Some(rel) = cleaned[from..].find(op) {
                let start = from + rel;
                let end = start + op.len();
                if !overlaps(&occupied, start, end) {
                    seen.insert(op.to_string());
                    occupied.push((start, end));
                    hits.push((
                        start,
                        SyntaxItem {
                            token: op.to_string(),
                            category: cat.to_string(),
                            en: en.to_string(),
                            desc: desc.to_string(),
                        },
                    ));
                    break;
                }
                from = start + 1;
            }
        }
    }

    hits.sort_by_key(|(pos, _)| *pos);
    hits.into_iter().map(|(_, item)| item).collect()
}
