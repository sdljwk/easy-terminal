"""Inline Shell operator, redirection, expansion, and history-variable explainer."""

from __future__ import annotations

import re

# (token, category, english_name, zh_meaning)
SHELL_OPERATORS: list[tuple[str, str, str, str]] = [
    # History & special expansions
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
    # Redirections (ordered longer-first to avoid partial shadows)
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
    # Pipelines & control operators
    ("|&", "管道", "Pipe Stdout+Stderr", "同时把标准输出和错误输出传给下一个命令（等价于 `2>&1 |`）"),
    ("||", "控制", "Logical OR", "前一条命令失败（退出码≠0）时，才执行后一条"),
    ("&&", "控制", "Logical AND", "前一条命令成功（退出码=0）时，才执行后一条"),
    ("|", "管道", "Pipe", "把左侧命令的标准输出传给右侧命令作为输入"),
    (";", "控制", "Command Separator", "顺序执行，无论前一条成功或失败都继续"),
    ("&", "控制", "Background Job", "将命令放到后台异步运行（终端立即可用）"),
]

# Regex patterns for dynamic shell expansions
SHELL_PATTERNS: list[tuple[str, str, str, str]] = [
    (r"\$\{([A-Za-z_]\w*):-([^}]*)\}", "展开", "Default Value", "若 `{0}` 未设置或为空，则使用默认值 `{1}`"),
    (r"\$\{([A-Za-z_]\w*):=([^}]*)\}", "展开", "Assign Default", "若 `{0}` 未设置或为空，则赋默认值 `{1}` 并返回"),
    (r"\$\{([A-Za-z_]\w*):\?([^}]*)\}", "展开", "Require Variable", "若 `{0}` 未设置或为空，则报错 `{1}` 并终止"),
    (r"\$\{([A-Za-z_]\w*):\+([^}]*)\}", "展开", "Alternate Value", "若 `{0}` 已设置且非空，则替换为 `{1}`"),
    (r"\$\{#([A-Za-z_]\w*)\}", "展开", "String Length", "获取变量 `{0}` 的字符长度"),
    (r"\$\([^)]+\)", "替换", "Command Substitution", "先执行括号内命令，再把输出结果替换到此处"),
    (r"<\([^)]+\)", "替换", "Process Substitution (In)", "把命令输出伪装成临时可读文件路径传给左侧命令"),
    (r">\([^)]+\)", "替换", "Process Substitution (Out)", "把输出写入一个临时文件描述符并交给括号内命令处理"),
]

_OP_MAP = {op: (cat, en, zh) for op, cat, en, zh in SHELL_OPERATORS}

# Standalone lookup tokens (exact match)
def lookup_standalone_operator(raw: str) -> list[dict[str, str]] | None:
    s = raw.strip()
    if s in _OP_MAP:
        cat, en, zh = _OP_MAP[s]
        return [{"token": s, "category": cat, "en": en, "zh": zh}]
    for pat, cat, en, zh_tmpl in SHELL_PATTERNS:
        m = re.fullmatch(pat, s)
        if m:
            groups = m.groups()
            zh = zh_tmpl.format(*groups) if groups else zh_tmpl
            return [{"token": s, "category": cat, "en": en, "zh": zh}]
    return None


def _strip_quoted_segments(line: str) -> str:
    """Replace single-quoted content with spaces so operators inside literal strings aren't falsely flagged."""
    out: list[str] = []
    in_single = False
    escaped = False
    for ch in line:
        if escaped:
            out.append(" ")
            escaped = False
            continue
        if ch == "\\" and not in_single:
            out.append(" ")
            escaped = True
            continue
        if ch == "'":
            in_single = not in_single
            out.append(" ")
            continue
        out.append(" " if in_single else ch)
    return "".join(out)


def detect_shell_syntax(raw_line: str) -> list[dict[str, str]]:
    """
    Scan a shell command line outside single quotes and return deduplicated operator/expansion
    explanations in order of first appearance.
    """
    if not raw_line or not raw_line.strip():
        return []

    cleaned = _strip_quoted_segments(raw_line)
    # Remove literal single-arg standalone match first
    hits: list[tuple[int, dict[str, str]]] = []
    seen: set[str] = set()
    occupied: list[tuple[int, int]] = []

    def is_overlapping(start: int, end: int) -> bool:
        return any(not (end <= s or start >= e) for s, e in occupied)

    # 1. Dynamic parameter / command substitution patterns
    for pat, cat, en, zh_tmpl in SHELL_PATTERNS:
        for m in re.finditer(pat, cleaned):
            tok = raw_line[m.start() : m.end()]
            if tok in seen or is_overlapping(m.start(), m.end()):
                continue
            groups = m.groups()
            zh = zh_tmpl.format(*groups) if groups else zh_tmpl
            seen.add(tok)
            occupied.append((m.start(), m.end()))
            hits.append((m.start(), {"token": tok, "category": cat, "en": en, "zh": zh}))

    # 2. Fixed operators (longer-first)
    for op, cat, en, zh in SHELL_OPERATORS:
        if op in seen:
            continue
        if len(op) == 1:
            # Avoid matching > inside >=, & inside &>, etc. via occupied spans
            for idx, ch in enumerate(cleaned):
                if ch != op or is_overlapping(idx, idx + 1):
                    continue
                # Ignore trailing & immediately after 2> or > (handled by 2>&1)
                if op == "&" and idx > 0 and cleaned[idx - 1] in (">", "<"):
                    continue
                # Ignore > when it's part of -> or =>
                if op == ">" and idx > 0 and cleaned[idx - 1] in ("-", "="):
                    continue
                # Require space or boundary for standalone trailing '&'
                if op == "&" and idx + 1 < len(cleaned) and not cleaned[idx + 1].isspace():
                    continue
                # Ignore `|` inside regex alternation `foo|bar` when wrapped in double quotes? Keep it simple
                seen.add(op)
                occupied.append((idx, idx + 1))
                hits.append((idx, {"token": op, "category": cat, "en": en, "zh": zh}))
                break
        else:
            start = cleaned.find(op)
            while start != -1:
                end = start + len(op)
                if not is_overlapping(start, end):
                    seen.add(op)
                    occupied.append((start, end))
                    hits.append((start, {"token": op, "category": cat, "en": en, "zh": zh}))
                    break
                start = cleaned.find(op, start + 1)

    hits.sort(key=lambda pair: pair[0])
    return [item for _, item in hits]
