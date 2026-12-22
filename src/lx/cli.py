"""Main CLI dispatcher for 简单终端 (easy-terminal / lx) — pure inline terminal UX."""

from __future__ import annotations

import json
import os
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

from . import __version__
from . import hotkeys as HK
from . import parser as P
from . import renderer as R
from . import shell_init as SI
from . import shell_syntax as SS
from . import store as S


def _is_cjk_query(text: str) -> bool:
    return bool(re.search(r"[\u4e00-\u9fff]", text))


def _flag_dict_from_list(raw_flags: list[str]) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for item in raw_flags:
        parts = [p.strip() for p in item.split(":", 2)]
        if len(parts) >= 3 and parts[0]:
            out[parts[0]] = [parts[1], parts[2]]
    return out


def _save_entry_to_target(cmd_name: str, entry: dict[str, Any], local: bool = False) -> Path:
    if local:
        target = S.find_project_local_dict() or (Path.cwd() / ".lx.json")
        data = S.load_json(target, {"commands": {}})
        if not isinstance(data, dict):
            data = {"commands": {}}
        if "commands" not in data or not isinstance(data["commands"], dict):
            data = {"commands": data}
        data["commands"][cmd_name] = entry
        S.save_json(target, data)
        return target
    custom = S.load_custom_dict()
    custom[cmd_name] = entry
    S.save_json(S.CUSTOM_DICT_FILE, custom)
    return S.CUSTOM_DICT_FILE


def handle_packs(args: list[str]) -> None:
    if args and args[0] in ("enable", "disable") and len(args) >= 2:
        action, name = args[0], args[1].lower()
        if name == "core" and action == "disable":
            print(f"\n  {R.RED('✘ core 为核心基础词包，不能禁用。')}\n")
            sys.exit(1)
        S.set_pack_enabled(name, enabled=(action == "enable"))
        label = "已启用" if action == "enable" else "已禁用"
        print(f"\n  {R.GREEN('✔ 词包')} {R.BOLD(name)} {label}\n")
        return

    items = S.list_all_packs()
    bar_w = R.term_bar_width()
    print()
    print(f" {R.CYAN('╭' + '─' * bar_w + '╮')}")
    print(f"  {R.YELLOW('📦 词包管理')}  {R.DIM(f'(共 {len(items)} 个词包)')}")
    print(f" {R.DIM('├' + '─' * bar_w + '┤')}")
    for item in items:
        state = R.GREEN("启用") if item["enabled"] else R.DIM("禁用")
        src = "内置" if item["source"] == "builtin" else "用户"
        print(
            f"  [{state}] {R.BOLD(R.CYAN(item['name']))}  {R.DIM(src + ' v' + item['version'])}"
            f"  — {item['commands']} 命令 / {item['aliases']} 别名 / {item['danger']} 预警"
        )
        if item["description"]:
            print(f"       {R.DIM(item['description'])}")
    print(f" {R.DIM('├' + '─' * bar_w + '┤')}")
    print(f"  {R.DIM('切换示例: lx --packs disable cloud   |   lx --packs enable cloud')}")
    print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}")
    print()


def handle_list_custom(bundle: dict[str, Any]) -> None:
    custom = S.load_custom_dict()
    proj_path: Path | None = bundle.get("project_path")
    bar_w = R.term_bar_width()
    print()
    print(f" {R.CYAN('╭' + '─' * bar_w + '╮')}")
    print(f"  {R.YELLOW('🛠  自定义词库')}  {R.DIM(str(S.CUSTOM_DICT_FILE))}")
    if proj_path:
        print(f"  {R.MAGENTA('📁 项目词库:')} {proj_path} ({len(bundle.get('project_keys', set()))} 条)")
    print(f" {R.DIM('├' + '─' * bar_w + '┤')}")
    if not custom:
        print(f"  {R.DIM('暂无自定义词条。示例: lx --add mytool --en \"My Tool\" --zh \"自定义工具\"')}")
    else:
        for k, v in sorted(custom.items()):
            zh = v.get("zh", "")
            ety = v.get("etymology", k)
            fc = len(v.get("flags", {}))
            print(f"  {R.CYAN(k):<18} {ety}  —  {zh}  {R.DIM(f'({fc} 参数)')}")
    print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}")
    print()


def handle_add_custom(args: list[str], local: bool = False) -> None:
    if not args:
        print(f"\n  {R.RED('✘ 用法: lx --add <命令名> [--en 英文词源] [--zh 中文说明] [--flag \"-a:all:全部\"] [--example \"命令::说明\"] [--history 助记] [--local] [--ai]')}\n")
        sys.exit(1)

    cmd_name = args[0]
    rest = args[1:]
    en = ""
    zh = ""
    history = ""
    case_tip = ""
    raw_flags: list[str] = []
    examples: list[list[str]] = []
    use_ai = False
    i = 0
    while i < len(rest):
        tok = rest[i]
        if tok == "--en" and i + 1 < len(rest):
            en = rest[i + 1]
            i += 2
        elif tok == "--zh" and i + 1 < len(rest):
            zh = rest[i + 1]
            i += 2
        elif tok == "--history" and i + 1 < len(rest):
            history = rest[i + 1]
            i += 2
        elif tok == "--case" and i + 1 < len(rest):
            case_tip = rest[i + 1]
            i += 2
        elif tok == "--flag" and i + 1 < len(rest):
            raw_flags.append(rest[i + 1])
            i += 2
        elif tok == "--example" and i + 1 < len(rest):
            val = rest[i + 1]
            if "::" in val:
                c_ex, d_ex = val.split("::", 1)
                examples.append([c_ex.strip(), d_ex.strip()])
            else:
                examples.append([val.strip(), ""])
            i += 2
        elif tok == "--local":
            local = True
            i += 1
        elif tok == "--ai":
            use_ai = True
            i += 1
        else:
            i += 1

    if use_ai and not zh:
        bundle = S.load_runtime_bundle()
        ai_entry = P.ai_fetch_command_entry(cmd_name, bundle["cache"])
        if ai_entry:
            target = _save_entry_to_target(cmd_name, ai_entry, local=local)
            print(f"\n  {R.GREEN('✔ 已通过 AI 生成并写入')} {R.BOLD(cmd_name)} → {R.DIM(str(target))}\n")
            return
        print(f"\n  {R.RED('✘ 本地 AI CLI 未返回有效词条，请改用参数或交互方式添加。')}\n")
        sys.exit(1)

    # Interactive mode when no --zh / --en / --flag provided
    if not (en or zh or raw_flags or examples or history):
        try:
            en = input(R.BOLD(f"  [{cmd_name}] 英文词源 (如 [M]y [T]ool): ")).strip()
            zh = input(R.BOLD(f"  [{cmd_name}] 中文说明: ")).strip()
            history = input(R.DIM(f"  [{cmd_name}] 一句话助记/冷知识 (可选回车跳过): ")).strip()
        except (EOFError, KeyboardInterrupt):
            print("\n  已取消。")
            return

    entry: dict[str, Any] = {
        "etymology": en or cmd_name,
        "zh": zh or "自定义命令",
        "flags": _flag_dict_from_list(raw_flags),
        "examples": examples,
    }
    if history:
        entry["history"] = history
    if case_tip:
        entry["case_tip"] = case_tip

    target = _save_entry_to_target(cmd_name, entry, local=local)
    print(f"\n  {R.GREEN('✔ 已保存自定义词条')} {R.BOLD(R.CYAN(cmd_name))} → {R.DIM(str(target))}\n")


def handle_edit_custom(cmd_name: str, bundle: dict[str, Any]) -> None:
    custom = S.load_custom_dict()
    base = custom.get(cmd_name) or bundle["commands"].get(cmd_name) or {
        "etymology": cmd_name,
        "zh": "",
        "flags": {},
        "examples": [],
        "history": "",
    }
    editor = os.environ.get("VISUAL") or os.environ.get("EDITOR") or "nano"
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as tf:
        tf.write(json.dumps(base, ensure_ascii=False, indent=2) + "\n")
        tmp_path = Path(tf.name)
    try:
        rc = subprocess.call([editor, str(tmp_path)])
        if rc != 0:
            print(f"\n  {R.RED('✘ 编辑器异常退出，未保存。')}\n")
            return
        parsed = json.loads(tmp_path.read_text(encoding="utf-8"))
        if not isinstance(parsed, dict):
            raise ValueError("根节点必须是 JSON 对象")
        custom[cmd_name] = parsed
        S.save_json(S.CUSTOM_DICT_FILE, custom)
        print(f"\n  {R.GREEN('✔ 已更新自定义词条')} {R.BOLD(R.CYAN(cmd_name))}\n")
    except Exception as e:
        print(f"\n  {R.RED('✘ JSON 校验失败，未保存:')} {e}\n")
        sys.exit(1)
    finally:
        tmp_path.unlink(missing_ok=True)


def handle_del_custom(cmd_name: str) -> None:
    custom = S.load_custom_dict()
    if cmd_name not in custom:
        print(f"\n  {R.YELLOW('⚠ 自定义词库中不存在:')} {cmd_name}\n")
        return
    del custom[cmd_name]
    S.save_json(S.CUSTOM_DICT_FILE, custom)
    print(f"\n  {R.GREEN('✔ 已删除自定义词条:')} {R.BOLD(cmd_name)}\n")


def handle_export_import(mode: str, path_str: str) -> None:
    p = Path(path_str).expanduser()
    if mode == "export":
        custom = S.load_custom_dict()
        S.save_json(p, custom)
        print(f"\n  {R.GREEN('✔ 已导出')} {len(custom)} 条自定义词条 → {p}\n")
        return
    data = S.load_json(p, None)
    if not isinstance(data, dict):
        print(f"\n  {R.RED('✘ 导入失败，文件不是有效 JSON 对象:')} {p}\n")
        sys.exit(1)
    custom = S.load_custom_dict()
    added = 0
    for k, v in data.items():
        if isinstance(v, dict):
            custom[k] = v
            added += 1
    S.save_json(S.CUSTOM_DICT_FILE, custom)
    print(f"\n  {R.GREEN('✔ 已导入')} {added} 条自定义词条 ← {p}\n")


def show_notebook() -> None:
    book = S.load_json(S.NOTEBOOK_FILE, {})
    bar_w = R.term_bar_width()
    print()
    print(f" {R.CYAN('╭' + '─' * bar_w + '╮')}")
    print(f"  {R.YELLOW('📓 个人命令生词本')}  {R.DIM(f'(共 {len(book)} 条记录)')}")
    print(f" {R.DIM('├' + '─' * bar_w + '┤')}")
    if not book:
        print(f"  {R.DIM('生词本还是空的，先查几条命令试试吧。')}")
    else:
        ranked = sorted(book.items(), key=lambda kv: (-kv[1].get("count", 0), kv[0]))
        for name, info in ranked[:20]:
            cnt = info.get("count", 1)
            zh = info.get("zh", "")
            last_seen = info.get("last_seen", "")
            print(f"  {R.CYAN(name):<18} {R.YELLOW(str(cnt) + '次'):<12} {zh}  {R.DIM(last_seen)}")
    print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}")
    print()


def run_quiz(bundle: dict[str, Any]) -> None:
    book = S.load_json(S.NOTEBOOK_FILE, {})
    pool_keys = list(book.keys()) if len(book) >= 3 else list(bundle["commands"].keys())
    if not pool_keys:
        print(R.DIM("词库为空。"))
        return
    cmd = random.choice(pool_keys)
    info = bundle["commands"].get(cmd) or book.get(cmd, {})
    print()
    print(f"  {R.YELLOW('🎴 词源闪卡抽查:')} 命令 {R.BOLD(R.CYAN(cmd))} 的英文原词和含义是什么？")
    if sys.stdin.isatty():
        try:
            input(R.DIM("  (想好后按回车揭晓答案...) "))
        except (EOFError, KeyboardInterrupt):
            print()
            return
    print(f"  {R.GREEN('答案:')} {R.highlight_etymology(info.get('etymology', cmd))}  —  {info.get('zh', '')}")
    if info.get("history"):
        print(f"  {R.MAGENTA('助记:')} {info['history']}")
    print()


def handle_save_last(args: list[str]) -> None:
    """Save the previous shell command into custom_dict.json (or project .lx.json with --local)."""
    local = "--local" in args
    rest = [a for a in args if a != "--local"]
    cmd_override = ""
    en = ""
    zh = ""
    history = ""
    i = 0
    while i < len(rest):
        if rest[i] == "--en" and i + 1 < len(rest):
            en = rest[i + 1]
            i += 2
        elif rest[i] == "--zh" and i + 1 < len(rest):
            zh = rest[i + 1]
            i += 2
        elif rest[i] == "--history" and i + 1 < len(rest):
            history = rest[i + 1]
            i += 2
        elif not cmd_override:
            cmd_override = rest[i]
            i += 1
        else:
            cmd_override += " " + rest[i]
            i += 1

    last_cmd, _ = (cmd_override.strip(), None) if cmd_override else S.read_last_history_command()
    if not last_cmd:
        print(f"\n  {R.RED('✘ 未获取到上一条 Shell 命令（先执行一条命令或直接传参数: lx --save-last \"命令\"）。')}\n")
        sys.exit(1)

    tokens = P.safe_tokenize(last_cmd)
    key = tokens[0] if tokens else last_cmd.split()[0]
    if not zh and sys.stdin.isatty():
        print(f"\n  {R.CYAN('上一条命令:')} {R.BOLD(last_cmd)}")
        try:
            key_in = input(R.BOLD(f"  词条名称 (回车默认 {key}): ")).strip()
            if key_in:
                key = key_in
            zh = input(R.BOLD("  中文用途说明: ")).strip()
            en = input(R.DIM("  英文词源 (可选回车跳过): ")).strip()
            history = input(R.DIM("  助记提示 (可选回车跳过): ")).strip()
        except (EOFError, KeyboardInterrupt):
            print("\n  已取消。")
            return

    entry: dict[str, Any] = {
        "etymology": en or key,
        "zh": zh or f"来自历史命令: {last_cmd}",
        "flags": {},
        "examples": [[last_cmd, zh or "历史收藏命令"]],
    }
    if history:
        entry["history"] = history

    target = _save_entry_to_target(key, entry, local=local)
    print(f"\n  {R.GREEN('✔ 已收藏上一条命令到')} {R.BOLD(R.CYAN(key))} → {R.DIM(str(target))}\n")


def handle_fix(args: list[str], bundle: dict[str, Any]) -> None:
    if args:
        last_cmd = " ".join(args)
        exit_code = None
    else:
        last_cmd, exit_code = S.read_last_history_command()
    if not last_cmd:
        print(f"\n  {R.YELLOW('⚠ 未检测到上一条命令，可直接传命令: lx --fix \"tar -xzf foo\"')}\n")
        return
    tips = P.diagnose_command_failure(last_cmd, exit_code)
    R.render_fix_card(last_cmd, exit_code, tips)
    explain_command_line(last_cmd, bundle, inline=True, record_nb=False)


def handle_chinese_search(query: str, bundle: dict[str, Any], inline: bool = False) -> None:
    commands = bundle["commands"]
    zh_synonyms = bundle["zh_synonyms"]
    q_low = query.strip().lower()

    scored: list[tuple[int, str, dict[str, Any]]] = []
    # Expand synonym hits
    syn_targets: set[str] = set()
    for syn_k, targets in zh_synonyms.items():
        if syn_k.lower() in q_low or q_low in syn_k.lower():
            syn_targets.update(targets)

    for cmd_name, info in commands.items():
        score = 0
        if cmd_name in syn_targets:
            score += 120
        zh_text = str(info.get("zh", "")).lower()
        ety_text = str(info.get("etymology", "")).lower()
        hist_text = str(info.get("history", "")).lower()
        examples_text = " ".join(
            f"{e[0]} {e[1]}" if isinstance(e, (list, tuple)) and len(e) >= 2 else str(e)
            for e in info.get("examples", [])
        ).lower()
        if q_low in zh_text:
            score += 80
        if q_low in cmd_name.lower():
            score += 70
        if q_low in examples_text:
            score += 45
        if q_low in hist_text or q_low in ety_text:
            score += 25
        # Character overlap fallback for multi-word Chinese queries
        if score == 0:
            hits = sum(1 for ch in q_low if ch.strip() and ch in zh_text + examples_text)
            if hits >= min(2, len(q_low)):
                score = hits * 10
        if score > 0:
            scored.append((score, cmd_name, info))

    scored.sort(key=lambda x: (-x[0], x[1]))
    top = scored[:6]
    bar_w = R.term_bar_width()
    print()
    print(f" {R.CYAN('╭' + '─' * bar_w + '╮')}")
    print(f"  {R.YELLOW('🔍 中文反查:')} {R.BOLD(query)}")
    print(f" {R.DIM('├' + '─' * bar_w + '┤')}")
    if not top:
        print(f"  {R.DIM('离线词库暂未匹配到相关命令。换个关键词试试，或用 `lx --add` 收录。')}")
        print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}\n")
        return

    for idx, (_, name, info) in enumerate(top, 1):
        print(f"  {R.GREEN('[' + str(idx) + ']')} {R.BOLD(R.CYAN(name)):<18} {R.highlight_etymology(info.get('etymology', name))}  —  {info.get('zh', '')}")
        ex = info.get("examples") or []
        if ex and isinstance(ex[0], (list, tuple)) and len(ex[0]) >= 2:
            print(f"       {R.DIM('示例:')} {ex[0][0]}  {R.DIM('# ' + ex[0][1])}")
    print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}")

    # Pure inline numbered quick-pick (no split-pane / no fzf)
    if not inline and sys.stdin.isatty() and sys.stdout.isatty():
        try:
            pick = input(R.DIM(f"  输入编号 [1-{len(top)}] 查看完整词源拆解（回车跳过）> ")).strip()
            if pick.isdigit() and 1 <= int(pick) <= len(top):
                chosen_cmd = top[int(pick) - 1][1]
                explain_command_line(chosen_cmd, bundle, inline=False, record_nb=True)
                return
        except (EOFError, KeyboardInterrupt):
            print()
    print()


def handle_prefix_match(prefix: str, bundle: dict[str, Any]) -> bool:
    """When user presses hotkey on a partial prefix like `chm`, `un`, `vir`, list matching commands inline."""
    commands = bundle["commands"]
    p_low = prefix.lower()
    matches = sorted(k for k in commands if k.lower().startswith(p_low))
    if not matches:
        return False
    bar_w = R.term_bar_width()
    print()
    print(f" {R.CYAN('╭' + '─' * bar_w + '╮')}")
    print(f"  {R.YELLOW('✨ 前缀联想:')} {R.BOLD(prefix)}  {R.DIM(f'(共 {len(matches)} 条匹配)')}")
    print(f" {R.DIM('├' + '─' * bar_w + '┤')}")
    for name in matches[:8]:
        info = commands[name]
        print(f"  {R.BOLD(R.CYAN(name)):<18} {R.highlight_etymology(info.get('etymology', name))}  —  {info.get('zh', '')}")
    print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}\n")
    return True


def explain_command_line(
    raw_line: str,
    bundle: dict[str, Any],
    inline: bool = False,
    record_nb: bool = True,
) -> None:
    line = raw_line.strip()
    if not line:
        return

    # 1. Pure standalone Shell operator / redirection / expansion (e.g. `lx '2>&1'`, `lx '&&'`)
    standalone_op = SS.lookup_standalone_operator(line)
    if standalone_op:
        print()
        R.render_shell_syntax_card(standalone_op)
        print()
        return

    # 2. Pure Chinese intent search
    if _is_cjk_query(line) and not re.match(r"^[a-zA-Z0-9_./-]+\s+", line):
        handle_chinese_search(line, bundle, inline=inline)
        return

    commands = bundle["commands"]
    aliases = bundle["aliases"]
    common_flags = bundle["common_flags"]
    danger_patterns = bundle["danger_patterns"]
    custom_keys = bundle.get("custom_keys", set())
    project_keys = bundle.get("project_keys", set())

    syntax_items = SS.detect_shell_syntax(line)
    segments = P.split_pipeline_segments(line)
    danger_alerts = P.detect_danger(line, danger_patterns)

    if len(segments) > 1:
        print(f"\n  {R.YELLOW('⛓  复合命令共 ' + str(len(segments)) + ' 段:')} {R.DIM(line)}")

    rendered_any = False
    for seg in segments:
        tokens = P.safe_tokenize(seg)
        if not tokens:
            continue

        # Skip leading sudo / env / command wrappers while noting them
        wrapper_notes: list[str] = []
        while tokens and tokens[0] in ("sudo", "command", "env", "nohup"):
            wrapper_notes.append(tokens.pop(0))
        if not tokens:
            continue

        cmd_name = tokens[0]
        rest = tokens[1:]
        resolved_name, info, alias_note = P.resolve_command_info(cmd_name, commands, aliases)
        if wrapper_notes:
            alias_note = (", ".join(wrapper_notes) + " → " + alias_note).strip(" →")

        # Partial prefix match when single token is unknown
        if info is None and len(segments) == 1 and not rest and handle_prefix_match(cmd_name, bundle):
            rendered_any = True
            break

        # AI fallback only when interactive/full lookup (skip slow AI on inline single-prefix)
        source_badge = "[离线词库 · 0ms]"
        if resolved_name in project_keys:
            source_badge = "[项目词库]"
        elif resolved_name in custom_keys:
            source_badge = "[自定义词库]"

        if info is None and not inline:
            ai_entry = P.ai_fetch_command_entry(cmd_name, bundle["cache"])
            if ai_entry:
                info = ai_entry
                source_badge = "[AI 缓存]"

        if info is None:
            bar_w = R.term_bar_width()
            print(f"\n {R.CYAN('╭' + '─' * bar_w + '╮')}")
            print(f"  {R.BOLD(R.YELLOW(cmd_name))}  —  {R.DIM('离线词库暂未收录，可用 `lx --add ' + cmd_name + '` 添加或 `lx --add ' + cmd_name + ' --ai` 自动生成')}")
            print(f" {R.CYAN('╰' + '─' * bar_w + '╯')}")
            rendered_any = True
            continue

        flag_items, subcmds, _ = P.expand_tokens_to_flags(resolved_name, rest, info, common_flags)
        R.render_command_card(
            resolved_name,
            info,
            flag_items,
            subcmds=subcmds,
            danger_alerts=danger_alerts if not rendered_any else None,
            source_badge=source_badge,
            compact=len(segments) > 1,
            alias_note=alias_note,
            case_rules=bundle.get("case_rules"),
        )
        if record_nb and not inline:
            S.record_to_notebook(resolved_name, line, info.get("etymology", resolved_name), info.get("zh", ""))
        rendered_any = True

    if syntax_items:
        print()
        R.render_shell_syntax_card(syntax_items)

    if rendered_any or syntax_items:
        print()


def print_help() -> None:
    hk_label = HK.format_hotkeys_label(HK.get_current_hotkeys())
    print(
        f"""
{R.BOLD(R.CYAN('简单终端 (easy-terminal / lx)'))} {R.DIM('v' + __version__)} — Linux & 云计算命令英文词源助记终端助手

{R.YELLOW('核心用法 (纯终端内联，无分屏):')}
  lx tar -xzvf                    拆解命令与参数英文原词
  lx 'ps aux | grep nginx 2>&1'   同时拆解管道与 Shell 重定向符号
  lx '2>&1' / lx '&&' / lx '${{VAR:-x}}'   单独查询 Shell 符号含义
  lx 查端口占用 / lx 虚拟机         中文反查 + 内联编号快速展开
  {R.CYAN(hk_label)}              敲命令中途按快捷键即时弹出词源卡片

{R.YELLOW('历史联动与排查:')}
  lx --last                       直接拆解上一条执行过的 Shell 命令
  lx --save-last [--local]        收藏上一条命令到个人词库（加 --local 存 .lx.json）
  lx --fix                        诊断上一条失败命令（退出码 + 排查建议）

{R.YELLOW('词库与词包管理:')}
  lx --add <cmd> [--en/--zh/--flag/--example/--history/--local/--ai]
  lx --edit <cmd>                 用编辑器修改词条（自动校验 JSON）
  lx --del <cmd>                  删除自定义词条
  lx --custom                     查看自定义词库与当前项目 .lx.json
  lx --export <file> / --import <file>
  lx --packs [enable|disable <name>]   管理内置/用户 JSON 词包

{R.YELLOW('学习、快捷键与 Shell 集成:')}
  lx -b / --book                  查看个人命令生词本排行
  lx -q / --quiz                  词源闪卡随机抽查
  lx --clear-book                 清空生词本
  lx --hotkey [keys|show|reset]   修改即时提示快捷键（当前终端即时生效）
  lx init zsh / lx init bash      输出 Shell 内联集成脚本
"""
    )


def main(argv: list[str] | None = None) -> None:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args or args[0] in ("-h", "--help"):
        print_help()
        return
    if args[0] in ("-v", "--version"):
        print(f"easy-terminal (lx) {__version__}")
        return

    cmd = args[0]

    if cmd == "init":
        shell = args[1].lower() if len(args) >= 2 else ""
        if shell == "zsh":
            print(SI.generate_zsh_init(), end="")
            return
        if shell == "bash":
            print(SI.generate_bash_init(), end="")
            return
        print(f"用法: lx init zsh  或  lx init bash", file=sys.stderr)
        sys.exit(1)

    if cmd in ("--hotkey", "-k", "--bind"):
        HK.handle_hotkey_command(args[1:])
        return

    if cmd == "--packs":
        handle_packs(args[1:])
        return

    if cmd == "--export" and len(args) >= 2:
        handle_export_import("export", args[1])
        return
    if cmd == "--import" and len(args) >= 2:
        handle_export_import("import", args[1])
        return
    if cmd == "--add":
        handle_add_custom(args[1:])
        return
    if cmd == "--del" and len(args) >= 2:
        handle_del_custom(args[1])
        return
    if cmd == "--save-last" or cmd == "--prev":
        handle_save_last(args[1:])
        return
    if cmd == "--clear-book":
        S.save_json(S.NOTEBOOK_FILE, {})
        print(f"\n  {R.GREEN('✔ 已清空个人命令生词本。')}\n")
        return

    bundle = S.load_runtime_bundle(include_project=True)

    if cmd == "--custom":
        handle_list_custom(bundle)
        return
    if cmd == "--edit" and len(args) >= 2:
        handle_edit_custom(args[1], bundle)
        return
    if cmd in ("-b", "--book"):
        show_notebook()
        return
    if cmd in ("-q", "--quiz"):
        run_quiz(bundle)
        return
    if cmd == "--last":
        last_cmd, _ = S.read_last_history_command()
        if not last_cmd:
            print(f"\n  {R.YELLOW('⚠ 未检测到上一条 Shell 命令。')}\n")
            return
        print(f"\n  {R.DIM('上一条命令:')} {R.BOLD(last_cmd)}")
        explain_command_line(last_cmd, bundle, inline=False, record_nb=True)
        return
    if cmd == "--fix":
        handle_fix(args[1:], bundle)
        return

    inline = False
    if cmd == "--inline":
        inline = True
        args = args[1:]

    raw_line = " ".join(args).strip()
    if not raw_line:
        print_help()
        return
    explain_command_line(raw_line, bundle, inline=inline, record_nb=not inline)
