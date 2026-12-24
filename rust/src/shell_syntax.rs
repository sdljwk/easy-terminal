//! Inline Shell operator, redirection, expansion, and history-variable explainer.

use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct SyntaxItem {
    pub token: String,
    pub category: String,
    pub en: String,
    pub zh: String,
}

pub const SHELL_OPERATORS: &[(&str, &str, &str, &str)] = &[
    ("!!", "历史", "Previous Command", "上一条完整命令（常用于 `sudo !!`）"),
    ("!$", "历史", "Last Argument", "上一条命令的最后一个参数"),
    ("!^", "历史", "First Argument", "上一条命令的第一个参数"),
    ("!*", "历史", "All Arguments", "上一条命令的所有参数"),
    ("$?", "变量", "Exit Status", "上一条命令的退出码（0=成功，非 0=失败）"),
    ("$!", "变量", "Last Background PID", "最后一个后台进程的 PID"),
    ("$$", "变量", "Current Shell PID", "当前 Shell 进程的 PID"),
    ("$#", "变量", "Argument Count", "传递给脚本/函数的参数个数"),
    ("$@", "变量", "All Positional Params", "全部位置参数（双引号内保持各自边界）"),
    ("$*", "变量", "All Params as String", "全部位置参数合并为单个字符串"),
    ("&>/dev/null", "重定向", "Silence All Output", "同时丢弃标准输出和错误输出（静默运行）"),
    ("2>/dev/null", "重定向", "Silence Stderr", "丢弃错误输出（屏蔽报错刷屏）"),
    (">/dev/null", "重定向", "Silence Stdout", "丢弃标准输出（保留报错信息）"),
    ("2>&1", "重定向", "Merge Stderr to Stdout", "把错误输出(fd 2)合并进标准输出(fd 1)，方便统一管道过滤或写日志"),
    ("1>&2", "重定向", "Merge Stdout to Stderr", "把标准输出(fd 1)重定向到错误输出(fd 2)"),
    (">&2", "重定向", "Redirect to Stderr", "将当前输出发送到标准错误流(fd 2)"),
    ("&>>", "重定向", "Append Both Streams", "将标准输出和错误输出一并追加写入文件"),
    ("&>", "重定向", "Redirect Both Streams", "将标准输出和错误输出一并覆盖写入文件"),
    ("2>>", "重定向", "Append Stderr", "将错误输出追加写入文件"),
    ("2>", "重定向", "Redirect Stderr", "将错误输出覆盖写入文件"),
    ("<<<", "重定向", "Here-String", "把右侧字符串直接作为左侧命令的标准输入"),
    ("<<-", "重定向", "Here-Doc (Strip Tabs)", "多行输入块，自动剥离行首 Tab 缩进"),
    ("<<", "重定向", "Here-Document", "多行文本块作为标准输入，直到遇到结束标记"),
    (">>", "重定向", "Append Stdout", "追加写入文件末尾（不清空原内容）"),
    (">", "重定向", "Overwrite Stdout", "覆盖写入文件（⚠️ 会清空原文件内容）"),
    ("<", "重定向", "Input Redirection", "从指定文件读取标准输入"),
    ("|&", "管道", "Pipe Stdout+Stderr", "同时把标准输出和错误输出传给下一个命令（等价于 `2>&1 |`）"),
    ("||", "控制", "Logical OR", "前一条命令失败（退出码≠0）时，才执行后一条"),
    ("&&", "控制", "Logical AND", "前一条命令成功（退出码=0）时，才执行后一条"),
    ("|", "管道", "Pipe", "把左侧命令的标准输出传给右侧命令作为输入"),
    (";", "控制", "Command Separator", "顺序执行，无论前一条成功或失败都继续"),
    ("&", "控制", "Background Job", "将命令放到后台异步运行（终端立即可用）"),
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
                    category: "展开".to_string(),
                    en: "String Length".to_string(),
                    zh: format!("获取变量 `{var}` 的字符长度"),
                },
            ));
        }
    }
    for (op, en, zh_prefix, zh_mid) in [
        (":-", "Default Value", "若 `{v}` 未设置或为空，则使用默认值 ", ""),
        (":=", "Assign Default", "若 `{v}` 未设置或为空，则赋默认值 ", " 并返回"),
        (":?", "Require Variable", "若 `{v}` 未设置或为空，则报错 ", " 并终止"),
        (":+", "Alternate Value", "若 `{v}` 已设置且非空，则替换为 ", ""),
    ] {
        if let Some(pos) = body.find(op) {
            let var = &body[..pos];
            let val = &body[pos + op.len()..];
            if !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Some((
                    full_end,
                    SyntaxItem {
                        token: tok,
                        category: "展开".to_string(),
                        en: en.to_string(),
                        zh: format!("{}`{val}`{zh_mid}", zh_prefix.replace("{v}", var)),
                    },
                ));
            }
        }
    }
    None
}

fn match_subst_at(s: &str, prefix: &str, cat: &str, en: &str, zh: &str) -> Option<(usize, usize, SyntaxItem)> {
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
            zh: zh.to_string(),
        },
    ))
}

pub fn lookup_standalone_operator(raw: &str) -> Option<Vec<SyntaxItem>> {
    let s = raw.trim();
    for &(op, cat, en, zh) in SHELL_OPERATORS {
        if s == op {
            return Some(vec![SyntaxItem {
                token: op.to_string(),
                category: cat.to_string(),
                en: en.to_string(),
                zh: zh.to_string(),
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
    for (prefix, cat, en, zh) in [
        ("$(", "替换", "Command Substitution", "先执行括号内命令，再把输出结果替换到此处"),
        ("<(", "替换", "Process Substitution (In)", "把命令输出伪装成临时可读文件路径传给左侧命令"),
        (">(", "替换", "Process Substitution (Out)", "把输出写入一个临时文件描述符并交给括号内命令处理"),
    ] {
        if s.starts_with(prefix) && s.ends_with(')') {
            if let Some((start, end, item)) = match_subst_at(s, prefix, cat, en, zh) {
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
    for (prefix, cat, en, zh) in [
        ("$(", "替换", "Command Substitution", "先执行括号内命令，再把输出结果替换到此处"),
        ("<(", "替换", "Process Substitution (In)", "把命令输出伪装成临时可读文件路径传给左侧命令"),
        (">(", "替换", "Process Substitution (Out)", "把输出写入一个临时文件描述符并交给括号内命令处理"),
    ] {
        let mut s_pos = 0usize;
        while s_pos < cleaned.len() {
            if let Some((rel_start, rel_end, item)) =
                match_subst_at(&cleaned[s_pos..], prefix, cat, en, zh)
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
    for &(op, cat, en, zh) in SHELL_OPERATORS {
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
                        zh: zh.to_string(),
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
                            zh: zh.to_string(),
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
