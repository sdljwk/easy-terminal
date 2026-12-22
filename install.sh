#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIST_BIN="$ROOT/dist/lx"
INSTALL_BIN="$HOME/.local/bin/lx"

if [ ! -f "$DIST_BIN" ] || [ "${1:-}" = "--build" ]; then
  python3 "$ROOT/scripts/build_zipapp.py"
fi

mkdir -p "$HOME/.local/bin" "$HOME/.local/share/lx"
cp "$DIST_BIN" "$INSTALL_BIN"
chmod +x "$INSTALL_BIN"

# Cleanly replace legacy shell_integration.sh block with `eval "$(lx init ...)"`
update_rc() {
  local rc_file="$1"
  local shell_name="$2"
  [ -f "$rc_file" ] || return 0

  python3 - "$rc_file" "$shell_name" <<'PY'
import pathlib, re, sys

rc = pathlib.Path(sys.argv[1])
sh = sys.argv[2]
text = rc.read_text(encoding="utf-8")

# Remove old block (either legacy or previous easy-terminal block)
pattern = re.compile(
    r"\n?# >>> (?:lx|easy-terminal)[^\n]*>>>\n.*?# <<< (?:lx|easy-terminal)[^\n]*<<<\n?",
    re.S,
)
text = pattern.sub("\n", text).rstrip() + "\n"

block = (
    f"\n# >>> easy-terminal (lx) 内联词源助记助手 >>>\n"
    f'command -v lx >/dev/null 2>&1 && eval "$(lx init {sh})"\n'
    f"# <<< easy-terminal (lx) <<<\n"
)
rc.write_text(text + block, encoding="utf-8")
PY
}

update_rc "$HOME/.zshrc" "zsh"
update_rc "$HOME/.bashrc" "bash"

echo "✔ 已安装 简单终端 (easy-terminal / lx) 到 $INSTALL_BIN"
echo "  请新开终端或执行: source ~/.zshrc  （Bash 用户执行 source ~/.bashrc）"
