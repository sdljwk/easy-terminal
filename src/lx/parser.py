"""Command tokenization, pipeline splitting, flag etymology expansion, danger detection, and AI fallback."""

from __future__ import annotations

import json
import os
import re
import shlex
import shutil
import subprocess
from pathlib import Path
from typing import Any

from .store import CACHE_FILE, save_json

SINGLE_DASH_WORD_CMDS = {"find", "java", "ffmpeg", "openssl", "tcpdump", "ip"}


def parse_chmod_mode(mode_str: str) -> str | None:
    if re.fullmatch(r"[0-7]{3,4}", mode_str):
        digits = mode_str[-3:]
        names = ["所有者(u)", "所属组(g)", "其他人(o)"]
        bits = {
            "0": "--- (无权限)",
            "1": "--x (仅执行)",
            "2": "-w- (仅写)",
            "3": "-wx (写+执行)",
            "4": "r-- (仅读)",
            "5": "r-x (读+执行)",
            "6": "rw- (读+写)",
            "7": "rwx (读+写+执行)",
        }
        parts = [f"{names[i]}={digits[i]}:{bits[digits[i]]}" for i in range(3)]
        prefix = ""
        if len(mode_str) == 4 and mode_str[0] != "0":
            sp = {"4": "SUID(4)", "2": "SGID(2)", "1": "Sticky(1)"}.get(mode_str[0], f"特殊位({mode_str[0]})")
            prefix = f"{sp} + "
        return prefix + " | ".join(parts)

    m = re.fullmatch(r"([ugoa]*)([+\-=])([rwxXst]+)", mode_str)
    if m:
        who_raw, op, perms = m.groups()
        who_map = {"u": "user(所有者)", "g": "group(组)", "o": "other(其他人)", "a": "all(所有人)"}
        who = "+".join(who_map[ch] for ch in (who_raw or "a"))
        op_map = {"+": "添加", "-": "移除", "=": "精确设为"}[op]
        perm_map = {"r": "read(读)", "w": "write(写)", "x": "execute(执行)", "X": "目录执行", "s": "SUID/SGID", "t": "sticky(防删)"}
        p_desc = "+".join(perm_map[ch] for ch in perms)
        return f"{who} {op_map} {p_desc}"
    return None


def probe_local_help_flags(cmd_name: str, wanted_flags: list[str]) -> dict[str, tuple[str, str]]:
    if not wanted_flags or not shutil.which(cmd_name):
        return {}
    try:
        proc = subprocess.run([cmd_name, "--help"], capture_output=True, text=True, timeout=1.5)
        help_text = (proc.stdout or "") + "\n" + (proc.stderr or "")
    except Exception:
        return {}
    if not help_text.strip():
        return {}

    found: dict[str, tuple[str, str]] = {}
    lines = help_text.splitlines()
    for flag in wanted_flags:
        pat = re.compile(rf"^\s*(?:-[A-Za-z0-9],\s*)?{re.escape(flag)}(?:\s+[A-Z_<>=]+|\s*=\S+)?\s+(.+)$")
        for line in lines:
            m = pat.match(line)
            if m:
                desc = m.group(1).strip()
                if len(desc) > 72:
                    desc = desc[:69] + "..."
                found[flag] = ("(来自本机 --help)", desc)
                break
    return found


def expand_tokens_to_flags(
    cmd_name: str,
    tokens: list[str],
    cmd_info: dict[str, Any],
    common_flags: dict[str, tuple[str, str]],
) -> tuple[list[tuple[str, str, str, str]], list[str], list[str]]:
    """Return (flag_items, subcmds, unknown_flags)."""
    cmd_flags = cmd_info.get("flags", {}) if cmd_info else {}
    flag_items: list[tuple[str, str, str, str]] = []
    subcmds: list[str] = []
    unknown_flags: list[str] = []
    seen_flags: set[str] = set()

    def lookup_single_flag(fl: str) -> tuple[str, str] | None:
        if fl in cmd_flags:
            return cmd_flags[fl]
        if fl in common_flags:
            return common_flags[fl]
        return None

    for idx, tok in enumerate(tokens):
        if tok == "--":
            break

        if cmd_name == "chmod" and not tok.startswith("-"):
            parsed = parse_chmod_mode(tok)
            if parsed:
                flag_items.append((tok, "mode(权限位)", parsed, "mode"))
                continue

        if tok.startswith("--") and len(tok) > 2:
            fl_key = tok.split("=", 1)[0]
            if fl_key in seen_flags:
                continue
            seen_flags.add(fl_key)
            hit = lookup_single_flag(fl_key)
            if hit:
                flag_items.append((tok, hit[0], hit[1], "exact" if fl_key in cmd_flags else "common"))
            else:
                unknown_flags.append(fl_key)
                flag_items.append((tok, "?", "本地词库暂未收录", "unknown"))
            continue

        if tok.startswith("-") and len(tok) > 1 and tok != "-":
            if tok in cmd_flags:
                if tok not in seen_flags:
                    seen_flags.add(tok)
                    flag_items.append((tok, cmd_flags[tok][0], cmd_flags[tok][1], "exact"))
                continue
            if cmd_name in SINGLE_DASH_WORD_CMDS and len(tok) > 2:
                if tok not in seen_flags:
                    seen_flags.add(tok)
                    hit = lookup_single_flag(tok)
                    if hit:
                        flag_items.append((tok, hit[0], hit[1], "exact"))
                    else:
                        unknown_flags.append(tok)
                        flag_items.append((tok, "?", "本地词库暂未收录", "unknown"))
                continue

            # Combined short flags: -xzvf -> -x, -z, -v, -f
            for ch in tok[1:]:
                fl = f"-{ch}"
                if fl in seen_flags:
                    continue
                seen_flags.add(fl)
                hit = lookup_single_flag(fl)
                if hit:
                    flag_items.append((fl, hit[0], hit[1], "exact" if fl in cmd_flags else "common"))
                else:
                    unknown_flags.append(fl)
                    flag_items.append((fl, "?", "本地词库暂未收录", "unknown"))
            continue

        # Subcommand candidate (first 1–2 bare words that exist in flags/subcommands or look like identifiers)
        if idx < 2 and re.fullmatch(r"[a-zA-Z][\w-]*", tok):
            if tok in cmd_flags:
                if tok not in seen_flags:
                    seen_flags.add(tok)
                    flag_items.append((tok, cmd_flags[tok][0], cmd_flags[tok][1], "sub"))
            elif tok in subcmds:
                continue
            else:
                subcmds.append(tok)

    # Probe local --help for any remaining unknown flags (fast, 1.5s timeout)
    if unknown_flags:
        probed = probe_local_help_flags(cmd_name, unknown_flags[:6])
        if probed:
            updated: list[tuple[str, str, str, str]] = []
            still_unknown: list[str] = []
            for raw, ety, zh, kind in flag_items:
                key = raw.split("=", 1)[0]
                if kind == "unknown" and key in probed:
                    updated.append((raw, probed[key][0], probed[key][1], "help"))
                else:
                    updated.append((raw, ety, zh, kind))
                    if kind == "unknown":
                        still_unknown.append(key)
            flag_items = updated
            unknown_flags = still_unknown

    return flag_items, subcmds, unknown_flags


def detect_danger(raw_line: str, danger_patterns: list[tuple[str, str]]) -> list[str]:
    alerts: list[str] = []
    for pat, msg in danger_patterns:
        try:
            if re.search(pat, raw_line):
                if msg not in alerts:
                    alerts.append(msg)
        except re.error:
            continue
    return alerts


def split_pipeline_segments(raw_line: str) -> list[str]:
    """Split a command line on top-level |, |&, &&, ||, ; while respecting quotes."""
    segments: list[str] = []
    buf: list[str] = []
    quote: str | None = None
    escaped = False
    i = 0
    n = len(raw_line)
    while i < n:
        ch = raw_line[i]
        if escaped:
            buf.append(ch)
            escaped = False
            i += 1
            continue
        if ch == "\\" and quote != "'":
            buf.append(ch)
            escaped = True
            i += 1
            continue
        if quote:
            buf.append(ch)
            if ch == quote:
                quote = None
            i += 1
            continue
        if ch in ("'", '"'):
            quote = ch
            buf.append(ch)
            i += 1
            continue
        if raw_line[i : i + 2] in ("&&", "||", "|&"):
            seg = "".join(buf).strip()
            if seg:
                segments.append(seg)
            buf = []
            i += 2
            continue
        if ch in ("|", ";"):
            seg = "".join(buf).strip()
            if seg:
                segments.append(seg)
            buf = []
            i += 1
            continue
        buf.append(ch)
        i += 1
    tail = "".join(buf).strip()
    if tail:
        segments.append(tail)
    return segments


def safe_tokenize(segment: str) -> list[str]:
    try:
        tokens = shlex.split(segment)
    except ValueError:
        tokens = segment.split()
    # Strip trailing redirections when extracting command tokens
    cleaned: list[str] = []
    skip_next = False
    redir_tokens = {">", ">>", "<", "<<", "<<<", "2>", "2>>", "&>", "&>>", "1>", "1>>"}
    for tok in tokens:
        if skip_next:
            skip_next = False
            continue
        if tok in redir_tokens:
            skip_next = True
            continue
        if tok in ("2>&1", "1>&2", ">&2", "&>/dev/null", "2>/dev/null", ">/dev/null"):
            continue
        if re.fullmatch(r"(?:\d*|&)(?:>>?|<<?)\S+", tok):
            continue
        cleaned.append(tok)
    return cleaned


def resolve_command_info(
    cmd_name: str,
    commands: dict[str, Any],
    aliases: dict[str, str],
) -> tuple[str, dict[str, Any] | None, str]:
    """Return (resolved_name, info_dict_or_None, alias_note)."""
    if cmd_name in commands:
        return cmd_name, commands[cmd_name], ""
    if cmd_name in aliases:
        target = aliases[cmd_name]
        base = target.split()[0]
        if base in commands:
            return base, commands[base], f"{cmd_name} → {target}"
    return cmd_name, None, ""


def diagnose_command_failure(cmd: str, exit_code: int | None) -> list[str]:
    """Pure-offline fast rules for `lx --fix` (inline, no external UI)."""
    tips: list[str] = []
    low = cmd.lower()
    if exit_code == 127:
        bin_name = (cmd.split() or ["命令"])[0]
        tips.append(f"退出码 127（command not found）：未找到 `{bin_name}`，检查拼写或是否已安装（`which {bin_name}`）。")
    elif exit_code == 126:
        tips.append("退出码 126（permission denied / not executable）：检查执行权限（`chmod +x`）或挂载选项。")
    elif exit_code == 130:
        tips.append("退出码 130（SIGINT）：你手动按了 Ctrl+C 中断了该命令。")
    elif exit_code == 137:
        tips.append("退出码 137（SIGKILL）：进程被强制杀死，最常见原因是内存溢出 OOM（可用 `dmesg | tail` 确认）。")
    elif exit_code == 143:
        tips.append("退出码 143（SIGTERM）：进程收到正常终止信号后退出。")

    if "permission denied" in low or exit_code == 126:
        tips.append("若只是权限不足，可直接在终端输入 `sudo !!` 以 root 身份重跑上一条命令。")
    if low.startswith("docker ") and exit_code not in (0, None):
        tips.append("Docker 常见排查：确认服务在运行（`systemctl status docker`）及当前用户是否在 docker 组。")
    if low.startswith("virsh ") and exit_code not in (0, None):
        tips.append("KVM/libvirt 常见排查：检查 `libvirtd` 状态或改用 `virsh -c qemu:///system ...`。")
    if low.startswith("kubectl ") and exit_code not in (0, None):
        tips.append("K8s 常见排查：确认 `kubectl config current-context` 与命名空间 `-n <ns>`。")
    if low.startswith("git push") and exit_code not in (0, None):
        tips.append("Git push 失败常见原因：远端有新提交，可先 `git pull --rebase` 再推送。")
    if low.startswith("rm ") and "-r" not in low and exit_code not in (0, None):
        tips.append("如果要删除非空目录，`rm` 需要加 `-r`（recursive 递归）；删除前务必确认路径。")
    if not tips and exit_code not in (0, None):
        tips.append(f"上一条命令以退出码 {exit_code} 结束，可补充具体报错信息或直接敲 `lx {cmd}` 先拆解参数含义。")
    return tips


def call_local_ai_json(prompt: str, timeout: int = 28) -> dict[str, Any] | None:
    """Invoke local Claude Code CLI (never broken claude-haha), fallback to ollama/codex."""
    candidates: list[list[str]] = []
    claude_real = Path.home() / ".local" / "bin" / "claude"
    if claude_real.is_file() and os.access(claude_real, os.X_OK):
        candidates.append([str(claude_real), "-p", prompt])
    elif shutil.which("claude"):
        candidates.append(["claude", "-p", prompt])
    if shutil.which("codex"):
        candidates.append(["codex", "exec", prompt])
    if shutil.which("ollama"):
        candidates.append(["ollama", "run", "qwen2.5:7b", prompt])

    for argv in candidates:
        try:
            proc = subprocess.run(argv, capture_output=True, text=True, timeout=timeout)
            if proc.returncode != 0:
                continue
            out = (proc.stdout or "").strip()
            m = re.search(r"\{[\s\S]*\}", out)
            if not m:
                continue
            data = json.loads(m.group(0))
            if isinstance(data, dict):
                return data
        except Exception:
            continue
    return None


def ai_fetch_command_entry(cmd_name: str, cache: dict[str, Any]) -> dict[str, Any] | None:
    prompt = (
        f"请用中文解释 Linux/云原生命令 `{cmd_name}`，严格只输出一个合法 JSON 对象（不要 markdown 代码块），"
        "字段如下："
        '{"etymology":"[首]字母高亮英文原词","zh":"简短中文含义","history":"一句话历史或助记口诀",'
        '"case_tip":"大小写规律(可选)","flags":{"-x":["english word","中文解释"]},'
        '"examples":[["示例命令","中文说明"]]}'
    )
    data = call_local_ai_json(prompt)
    if not data or not data.get("zh"):
        return None
    cache.setdefault("commands", {})[cmd_name] = data
    save_json(CACHE_FILE, cache)
    return data
