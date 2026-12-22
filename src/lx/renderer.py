"""ANSI color helpers, CJK-aware wrapping, and inline rounded-box card renderers."""

from __future__ import annotations

import os
import re
import shutil
import sys
import unicodedata
from typing import Any

USE_COLOR = sys.stdout.isatty() or os.environ.get("LX_FORCE_COLOR") == "1"


def c(code: str, text: str) -> str:
    if not USE_COLOR:
        return text
    return f"\033[{code}m{text}\033[0m"


def BOLD(s: str) -> str:
    return c("1", s)


def DIM(s: str) -> str:
    return c("2", s)


def CYAN(s: str) -> str:
    return c("1;36", s)


def YELLOW(s: str) -> str:
    return c("1;33", s)


def GREEN(s: str) -> str:
    return c("1;32", s)


def BLUE(s: str) -> str:
    return c("1;34", s)


def MAGENTA(s: str) -> str:
    return c("1;35", s)


def RED(s: str) -> str:
    return c("1;31", s)


def RED_BG(s: str) -> str:
    return c("1;37;41", s)


def WHITE(s: str) -> str:
    return c("0;37", s)


ANSI_RE = re.compile(r"\033\[[0-9;]*m")


def highlight_etymology(ety: str) -> str:
    if not USE_COLOR:
        return ety

    def repl(m: re.Match[str]) -> str:
        letters = m.group(1)
        return f"\033[1;33m[{letters}]\033[0m\033[1;37m"

    rendered = re.sub(r"\[([^\]]+)\]", repl, ety)
    return f"\033[1;37m{rendered}\033[0m"


def display_width(text: str) -> int:
    clean = ANSI_RE.sub("", text)
    w = 0
    for ch in clean:
        eaw = unicodedata.east_asian_width(ch)
        w += 2 if eaw in ("W", "F") else 1
    return w


def wrap_cjk(text: str, max_width: int, indent: str = "     ") -> list[str]:
    if max_width < 24:
        max_width = 60
    lines: list[str] = []
    cur = ""
    cur_w = 0
    for ch in text:
        ch_w = 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1
        if cur_w + ch_w > max_width and cur:
            lines.append(cur)
            cur = indent + ch
            cur_w = display_width(indent) + ch_w
        else:
            cur += ch
            cur_w += ch_w
    if cur:
        lines.append(cur)
    return lines or [""]


def term_bar_width() -> int:
    cols = shutil.get_terminal_size((88, 24)).columns
    return max(min(cols, 94) - 4, 48)


def render_command_card(
    cmd_name: str,
    info: dict[str, Any],
    flag_items: list[tuple[str, str, str, str]],
    subcmds: list[str] | None = None,
    danger_alerts: list[str] | None = None,
    source_badge: str = "",
    compact: bool = False,
    alias_note: str = "",
    case_rules: dict[str, Any] | None = None,
) -> None:
    bar_w = term_bar_width()
    ety = info.get("etymology", cmd_name)
    zh = info.get("zh", "")
    badge_str = f"   {DIM(source_badge)}" if source_badge else ""

    print()
    print(f" {CYAN('╭' + '─' * bar_w + '╮')}")
    print(f"  {GREEN('●')} {BOLD(CYAN(cmd_name))}  {DIM('—')}  {highlight_etymology(ety)}{badge_str}")
    if zh:
        for ln in wrap_cjk(zh, bar_w - 4, indent="    "):
            print(f"    {YELLOW(ln)}")
    if alias_note:
        print(f"    {MAGENTA('↳ 别名真身:')} {BOLD(alias_note)}")

    if danger_alerts:
        print(f" {RED('├' + '─' * bar_w + '┤')}")
        for alert in danger_alerts:
            for ln in wrap_cjk(alert, bar_w - 4, indent="       "):
                print(f"  {RED_BG(' 高危预警 ')} {RED(ln)}")

    if subcmds:
        print(f"    {DIM('子命令/参数:')} {BLUE(' '.join(subcmds))}")

    if flag_items:
        print(f" {DIM('├' + '─' * bar_w + '┤')}")
        print(f"  {CYAN('🔤 参数词根逐个拆解')}")
        for raw, ety_f, zh_f, kind in flag_items:
            tag = ""
            if kind == "help":
                tag = f" {DIM('[--help]')}"
            elif kind == "mode":
                tag = f" {YELLOW('[权限]')}"
            elif kind == "unknown":
                tag = f" {DIM('[未知]')}"
            left_pad = max(12 - display_width(raw), 1)
            line_text = f"{highlight_etymology(ety_f)} {DIM('—')} {zh_f}"
            wrapped = wrap_cjk(line_text, max(bar_w - 18, 28), indent=" " * 16)
            print(f"    {GREEN(raw)}{' ' * left_pad}{wrapped[0]}{tag}")
            for extra in wrapped[1:]:
                print(f"    {extra}")
    elif not compact and info.get("flags"):
        top_flags = list(info["flags"].items())[:5]
        print(f" {DIM('├' + '─' * bar_w + '┤')}")
        print(f"  {CYAN('📘 高频必背参数词根')} {DIM(f'（敲 lx {cmd_name} -参数 可逐字母精准拆解）')}")
        for fk, fv in top_flags:
            if not (isinstance(fv, (list, tuple)) and len(fv) >= 2):
                continue
            ety_f, zh_f = str(fv[0]), str(fv[1])
            left_pad = max(10 - display_width(fk), 1)
            line_text = f"{highlight_etymology(ety_f)} {DIM('—')} {zh_f}"
            wrapped = wrap_cjk(line_text, max(bar_w - 16, 28), indent=" " * 14)
            print(f"    {GREEN(fk)}{' ' * left_pad}{wrapped[0]}")
            for extra in wrapped[1:]:
                print(f"    {extra}")

    case_tip = info.get("case_tip") or info.get("case_rule")
    if case_tip:
        if case_rules and case_tip in case_rules:
            case_tip = case_rules[case_tip]
        print(f" {DIM('├' + '─' * bar_w + '┤')}")
        print(f"  {YELLOW('⚖️  大小写规律')}")
        for ln in wrap_cjk(str(case_tip), bar_w - 6, indent="    "):
            print(f"    {DIM(ln)}")

    history = info.get("history")
    if history:
        print(f" {DIM('├' + '─' * bar_w + '┤')}")
        print(f"  {YELLOW('💡 词源冷知识 / 助记口诀')}")
        for ln in wrap_cjk(str(history), bar_w - 6, indent="    "):
            print(f"    {WHITE(ln)}")

    examples = info.get("examples") or []
    if examples and not compact:
        print(f" {DIM('├' + '─' * bar_w + '┤')}")
        print(f"  {MAGENTA('🚀 实战高频示例')}")
        for ex in examples[:3]:
            if isinstance(ex, (list, tuple)) and len(ex) >= 2:
                print(f"    {GREEN('$')} {BOLD(GREEN(str(ex[0])))}")
                for ln in wrap_cjk(str(ex[1]), bar_w - 8, indent="      "):
                    print(f"      {WHITE(ln)}")
            else:
                print(f"    {GREEN('$')} {BOLD(GREEN(str(ex)))}")

    print(f" {CYAN('╰' + '─' * bar_w + '╯')}")


def render_shell_syntax_card(items: list[dict[str, str]]) -> None:
    """Compact inline card explaining Shell operators, redirections, and expansions."""
    if not items:
        return
    bar_w = term_bar_width()
    print(f" {BLUE('╭' + '─' * bar_w + '╮')}")
    print(f"  {YELLOW('⚡ Shell 符号与重定向拆解')}")
    print(f" {DIM('├' + '─' * bar_w + '┤')}")
    for item in items:
        tok = item["token"]
        cat = item["category"]
        en = item["en"]
        zh = item["zh"]
        left = f"  {CYAN(tok)}"
        pad = max(14 - display_width(tok), 1)
        body = f"[{cat}] {en} — {zh}"
        wrapped = wrap_cjk(body, max(bar_w - 18, 30), indent=" " * 18)
        print(f"{left}{' ' * pad}{WHITE(wrapped[0])}")
        for extra in wrapped[1:]:
            print(f"  {WHITE(extra)}")
    print(f" {BLUE('╰' + '─' * bar_w + '╯')}")


def render_fix_card(last_cmd: str, exit_code: int | None, tips: list[str]) -> None:
    bar_w = term_bar_width()
    rc_label = f"exit {exit_code}" if exit_code is not None else "未知退出码"
    print()
    print(f" {YELLOW('╭' + '─' * bar_w + '╮')}")
    print(f"  {YELLOW('🔧 上一条命令诊断')}  {DIM('(' + rc_label + ')')}  {BOLD(last_cmd)}")
    print(f" {DIM('├' + '─' * bar_w + '┤')}")
    for tip in tips:
        for ln in wrap_cjk(tip, bar_w - 4, indent="     "):
            print(f"  {GREEN('▸')} {ln}")
    print(f" {YELLOW('╰' + '─' * bar_w + '╯')}")
    print()
