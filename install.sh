#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIST_BIN="$ROOT/dist/lx"
INSTALL_BIN="$HOME/.local/bin/lx"
DATA_DIR="$HOME/.local/share/lx"
WELCOME_MARKER="$DATA_DIR/.welcome_shown"

if [ ! -f "$DIST_BIN" ] || [ "${1:-}" = "--build" ]; then
  if command -v cargo >/dev/null 2>&1 && [ -f "$ROOT/Cargo.toml" ]; then
    cargo build --release --manifest-path "$ROOT/Cargo.toml"
    mkdir -p "$ROOT/dist"
    cp "$ROOT/target/release/lx" "$DIST_BIN"
    chmod +x "$DIST_BIN"
  else
    python3 "$ROOT/scripts/build_zipapp.py"
  fi
fi

mkdir -p "$HOME/.local/bin" "$DATA_DIR"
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

# 仅首次安装时弹出一次角色 Logo 欢迎界面，后续更新/重装不再弹出
if [ ! -f "$WELCOME_MARKER" ]; then
  if [ -f "$ROOT/scripts/render_intro.py" ]; then
    python3 "$ROOT/scripts/render_intro.py" || true
  fi
  date -u +"%Y-%m-%dT%H:%M:%SZ" > "$WELCOME_MARKER"
fi

echo "✔ 已安装 简单终端 (easy-terminal / lx) 到 $INSTALL_BIN"
echo "  请新开终端或执行: source ~/.zshrc  （Bash 用户执行 source ~/.bashrc）"
