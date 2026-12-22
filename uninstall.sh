#!/usr/bin/env bash
set -euo pipefail

rm -f "$HOME/.local/bin/lx"

clean_rc() {
  local rc_file="$1"
  [ -f "$rc_file" ] || return 0
  python3 - "$rc_file" <<'PY'
import pathlib, re, sys

rc = pathlib.Path(sys.argv[1])
text = rc.read_text(encoding="utf-8")
pattern = re.compile(
    r"\n?# >>> (?:lx|easy-terminal)[^\n]*>>>\n.*?# <<< (?:lx|easy-terminal)[^\n]*<<<\n?",
    re.S,
)
new_text = pattern.sub("\n", text)
if new_text != text:
    rc.write_text(new_text, encoding="utf-8")
PY
}

clean_rc "$HOME/.zshrc"
clean_rc "$HOME/.bashrc"

echo "✔ 已卸载 ~/.local/bin/lx 并清理 Shell 启动项。"
echo "  用户数据（自定义词库/生词本/快捷键配置）保留在 ~/.local/share/lx/"
echo "  如需彻底清空数据，请手动执行: rm -rf ~/.local/share/lx"
