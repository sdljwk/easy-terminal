"""Data loading, modular pack manager, project-local .lx.json discovery, custom dict, notebook, and AI cache."""

from __future__ import annotations

import datetime
import json
import os
import re
import sys
import time
import zipfile
from pathlib import Path
from typing import Any

DATA_DIR = Path(os.environ.get("LX_DATA_DIR", str(Path.home() / ".local" / "share" / "lx")))
CACHE_FILE = DATA_DIR / "ai_cache.json"
NOTEBOOK_FILE = DATA_DIR / "notebook.json"
CUSTOM_DICT_FILE = DATA_DIR / "custom_dict.json"
CONFIG_FILE = DATA_DIR / "config.json"
HOTKEYS_SH_FILE = DATA_DIR / "hotkeys.sh"
USER_PACKS_DIR = DATA_DIR / "packs"

DEFAULT_HOTKEYS = ["alt+h", "ctrl+g", "alt+/"]


def load_json(path: Path, default: Any) -> Any:
    if not path.exists():
        return default
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return default


def save_json(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def load_config() -> dict[str, Any]:
    cfg = load_json(CONFIG_FILE, {})
    return cfg if isinstance(cfg, dict) else {}


def save_config(cfg: dict[str, Any]) -> None:
    save_json(CONFIG_FILE, cfg)


def get_disabled_packs() -> set[str]:
    cfg = load_config()
    raw = cfg.get("disabled_packs", [])
    return {str(x).lower() for x in raw} if isinstance(raw, list) else set()


def set_pack_enabled(name: str, enabled: bool) -> None:
    cfg = load_config()
    disabled = {str(x).lower() for x in cfg.get("disabled_packs", []) if isinstance(x, str)}
    key = name.strip().lower()
    if enabled:
        disabled.discard(key)
    else:
        disabled.add(key)
    cfg["disabled_packs"] = sorted(disabled)
    save_config(cfg)


def _discover_embedded_packs() -> dict[str, dict[str, Any]]:
    """Load packs from zipapp archive (lx_packs/*.json) or source tree (../../packs/*.json)."""
    packs: dict[str, dict[str, Any]] = {}

    # 1. Check if running inside a zipapp
    entry = sys.path[0] if sys.path else ""
    if entry and os.path.isfile(entry) and zipfile.is_zipfile(entry):
        try:
            with zipfile.ZipFile(entry, "r") as zf:
                for member in sorted(zf.namelist()):
                    if member.startswith("lx_packs/") and member.endswith(".json"):
                        data = json.loads(zf.read(member).decode("utf-8"))
                        name = str(data.get("name") or Path(member).stem).lower()
                        packs[name] = data
            if packs:
                return packs
        except Exception:
            pass

    # 2. Source checkout layout: src/lx/store.py -> ../../packs/*.json
    repo_packs = Path(__file__).resolve().parent.parent.parent / "packs"
    if repo_packs.is_dir():
        for pf in sorted(repo_packs.glob("*.json")):
            data = load_json(pf, None)
            if isinstance(data, dict):
                name = str(data.get("name") or pf.stem).lower()
                packs[name] = data

    return packs


def _discover_user_packs() -> dict[str, dict[str, Any]]:
    packs: dict[str, dict[str, Any]] = {}
    if USER_PACKS_DIR.is_dir():
        for pf in sorted(USER_PACKS_DIR.glob("*.json")):
            data = load_json(pf, None)
            if isinstance(data, dict):
                name = str(data.get("name") or pf.stem).lower()
                packs[name] = data
    return packs


def list_all_packs() -> list[dict[str, Any]]:
    embedded = _discover_embedded_packs()
    user_p = _discover_user_packs()
    disabled = get_disabled_packs()
    items: list[dict[str, Any]] = []
    for source, mapping in (("builtin", embedded), ("user", user_p)):
        for name, data in sorted(mapping.items()):
            items.append({
                "name": name,
                "source": source,
                "enabled": name not in disabled or name == "core",
                "description": data.get("description", ""),
                "version": data.get("version", "1.0.0"),
                "commands": len(data.get("commands", {})),
                "aliases": len(data.get("aliases", {})),
                "danger": len(data.get("danger_patterns", [])),
            })
    return items


def find_project_local_dict(start_dir: Path | None = None) -> Path | None:
    """Walk upward from CWD to nearest .git root looking for .lx.json."""
    cur = (start_dir or Path.cwd()).resolve()
    while True:
        candidate = cur / ".lx.json"
        if candidate.is_file():
            return candidate
        if (cur / ".git").exists():
            break
        parent = cur.parent
        if parent == cur:
            break
        cur = parent
    return None


def _normalize_flags(raw_flags: dict[str, Any]) -> dict[str, tuple[str, str]]:
    out: dict[str, tuple[str, str]] = {}
    for fk, fv in (raw_flags or {}).items():
        if isinstance(fv, (list, tuple)) and len(fv) >= 2:
            out[str(fk)] = (str(fv[0]), str(fv[1]))
    return out


def _normalize_entry(entry: dict[str, Any]) -> dict[str, Any]:
    out = dict(entry)
    out["flags"] = _normalize_flags(entry.get("flags", {}))
    return out


def merge_entry(base: dict[str, Any] | None, custom: dict[str, Any]) -> dict[str, Any]:
    """Deep-merge user/project entry over base entry."""
    if not base:
        return _normalize_entry(custom)
    merged = dict(base)
    for k in ("etymology", "zh", "history", "case_tip", "case_rule", "danger"):
        if custom.get(k):
            merged[k] = custom[k]
    if custom.get("tags"):
        merged["tags"] = list(dict.fromkeys(list(custom["tags"]) + list(base.get("tags", []))))
    merged_flags = _normalize_flags(base.get("flags", {}))
    for fk, fv in _normalize_flags(custom.get("flags", {})).items():
        merged_flags[fk] = fv
    merged["flags"] = merged_flags
    if custom.get("examples"):
        merged["examples"] = list(custom["examples"])
    return merged


def load_custom_dict() -> dict[str, Any]:
    raw = load_json(CUSTOM_DICT_FILE, {})
    return raw if isinstance(raw, dict) else {}


def load_runtime_bundle(include_project: bool = True) -> dict[str, Any]:
    """
    Build the active merged dictionary bundle:
      embedded packs (core first, then others) -> user packs -> AI cache -> user custom_dict.json -> project .lx.json
    """
    embedded = _discover_embedded_packs()
    user_packs = _discover_user_packs()
    disabled = get_disabled_packs()

    common_flags: dict[str, tuple[str, str]] = {}
    case_rules: dict[str, Any] = {}
    danger_patterns: list[tuple[str, str]] = []
    commands: dict[str, Any] = {}
    aliases: dict[str, str] = {}
    zh_synonyms: dict[str, list[str]] = {}

    def apply_pack(name: str, data: dict[str, Any]) -> None:
        if name in disabled and name != "core":
            return
        for fk, fv in _normalize_flags(data.get("common_flags", {})).items():
            common_flags[fk] = fv
        for ck, cv in data.get("case_rules", {}).items():
            case_rules[ck] = cv
        for item in data.get("danger_patterns", []):
            if isinstance(item, (list, tuple)) and len(item) >= 2:
                danger_patterns.append((str(item[0]), str(item[1])))
        for cmd_k, cmd_v in data.get("commands", {}).items():
            if isinstance(cmd_v, dict):
                commands[cmd_k] = merge_entry(commands.get(cmd_k), cmd_v)
        for ak, av in data.get("aliases", {}).items():
            aliases[str(ak)] = str(av)
        for zk, zv in data.get("zh_synonyms", {}).items():
            vals = list(zv) if isinstance(zv, (list, tuple)) else [str(zv)]
            existing = zh_synonyms.get(zk, [])
            zh_synonyms[zk] = list(dict.fromkeys(existing + vals))

    # Core always first
    if "core" in embedded:
        apply_pack("core", embedded["core"])
    for pname, pdata in sorted(embedded.items()):
        if pname != "core":
            apply_pack(pname, pdata)
    for pname, pdata in sorted(user_packs.items()):
        apply_pack(pname, pdata)

    # AI cache (only fills commands not already present)
    cache = load_json(CACHE_FILE, {"commands": {}, "zh_queries": {}})
    for ck, cv in cache.get("commands", {}).items():
        if ck not in commands and isinstance(cv, dict):
            commands[ck] = _normalize_entry(cv)

    # User custom dictionary
    custom = load_custom_dict()
    for ck, cv in custom.items():
        if isinstance(cv, dict):
            commands[ck] = merge_entry(commands.get(ck), cv)

    # Project-local .lx.json (highest priority)
    project_path: Path | None = None
    project_keys: set[str] = set()
    if include_project:
        project_path = find_project_local_dict()
        if project_path:
            pdata = load_json(project_path, {})
            if isinstance(pdata, dict):
                p_cmds = pdata.get("commands", pdata) if isinstance(pdata.get("commands"), dict) else pdata
                for ck, cv in p_cmds.items():
                    if isinstance(cv, dict) and not ck.startswith("$"):
                        commands[ck] = merge_entry(commands.get(ck), cv)
                        project_keys.add(ck)
                if isinstance(pdata.get("aliases"), dict):
                    for ak, av in pdata["aliases"].items():
                        aliases[str(ak)] = str(av)
                if isinstance(pdata.get("danger_patterns"), list):
                    for item in pdata["danger_patterns"]:
                        if isinstance(item, (list, tuple)) and len(item) >= 2:
                            danger_patterns.append((str(item[0]), str(item[1])))

    return {
        "common_flags": common_flags,
        "case_rules": case_rules,
        "danger_patterns": danger_patterns,
        "commands": commands,
        "aliases": aliases,
        "zh_synonyms": zh_synonyms,
        "custom_keys": set(custom.keys()),
        "project_path": project_path,
        "project_keys": project_keys,
        "cache": cache,
    }


def record_to_notebook(cmd_name: str, raw_query: str, ety: str, zh: str, flags_used: list[str] | None = None) -> None:
    if not cmd_name or cmd_name.startswith("-"):
        return
    book = load_json(NOTEBOOK_FILE, {})
    now_ts = int(time.time())
    now_str = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    entry = book.get(
        cmd_name,
        {
            "etymology": ety,
            "zh": zh,
            "count": 0,
            "first_seen": now_str,
            "last_seen": now_str,
            "last_ts": 0,
            "recent_queries": [],
        },
    )
    if now_ts - entry.get("last_ts", 0) > 45 or entry.get("count", 0) == 0:
        entry["count"] = entry.get("count", 0) + 1
    entry["etymology"] = ety
    entry["zh"] = zh
    entry["last_seen"] = now_str
    entry["last_ts"] = now_ts

    q_clean = raw_query.strip()
    if q_clean and q_clean != cmd_name:
        rq = [x for x in entry.get("recent_queries", []) if x != q_clean]
        rq.insert(0, q_clean)
        entry["recent_queries"] = rq[:3]

    book[cmd_name] = entry
    save_json(NOTEBOOK_FILE, book)


def read_last_history_command() -> tuple[str, int | None]:
    """Read last non-lx command from LX_LAST_CMD/LX_LAST_EXIT or fallback to shell history files."""
    env_cmd = os.environ.get("LX_LAST_CMD", "").strip()
    env_rc_raw = os.environ.get("LX_LAST_EXIT", "").strip()
    env_rc = int(env_rc_raw) if env_rc_raw.lstrip("-").isdigit() else None
    if env_cmd:
        return env_cmd, env_rc

    # Fallback: read tail of ~/.zsh_history or ~/.bash_history
    for hist_name in (".zsh_history", ".bash_history"):
        hp = Path.home() / hist_name
        if not hp.is_file():
            continue
        try:
            lines = hp.read_text(encoding="utf-8", errors="ignore").splitlines()
            for raw in reversed(lines[-40:]):
                # zsh extended history format `: 1700000000:0;cmd`
                m = re.match(r"^:\s*\d+:\d+;(.*)$", raw)
                cmd = (m.group(1) if m else raw).strip()
                if not cmd or cmd == "lx" or cmd.startswith("lx "):
                    continue
                return cmd, env_rc
        except Exception:
            continue
    return "", env_rc
