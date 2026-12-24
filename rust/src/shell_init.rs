//! Shell integration code generator for `lx init zsh` and `lx init bash`.

use std::env;

use crate::store::home_dir;

pub fn detect_lx_bin() -> String {
    if let Ok(exe) = env::current_exe() {
        if exe.exists() {
            return exe.to_string_lossy().to_string();
        }
    }
    let default = home_dir().join(".local").join("bin").join("lx");
    if default.exists() {
        return default.to_string_lossy().to_string();
    }
    "lx".to_string()
}

pub fn generate_zsh_init(lx_bin: Option<&str>) -> String {
    let bin_path = lx_bin.map(|s| s.to_string()).unwrap_or_else(detect_lx_bin);
    format!(
        r#"# 简单终端 (easy-terminal / lx) — Zsh 内联集成 (eval "$(lx init zsh)")
export PATH="$HOME/.local/bin:$PATH"

# 自动关闭 GNOME 终端对 Alt+H 菜单助记符的拦截
if [ -n "${{DBUS_SESSION_BUS_ADDRESS:-}}" ] && command -v gsettings >/dev/null 2>&1; then
  gsettings set org.gnome.Terminal.Legacy.Settings menu-accelerator-enabled false 2>/dev/null || true
fi

# 轻量历史联动：仅记录上一条非 lx 命令与退出码，无后台进程、无分屏
typeset -g _LX_LAST_CMD=""
typeset -g _LX_LAST_EXIT=0
typeset -g _LX_PENDING_CMD=""

_lx_preexec_hook() {{
  local _cmd="$1"
  case "$_cmd" in
    lx|lx\ *|noglob\ _lx_run*) ;;
    *) _LX_PENDING_CMD="$_cmd" ;;
  esac
}}

_lx_precmd_hook() {{
  local _rc=$?
  if [ -n "$_LX_PENDING_CMD" ]; then
    _LX_LAST_CMD="$_LX_PENDING_CMD"
    _LX_LAST_EXIT=$_rc
    _LX_PENDING_CMD=""
  fi
}}

autoload -Uz add-zsh-hook 2>/dev/null || true
if (( $+functions[add-zsh-hook] )); then
  add-zsh-hook -d preexec _lx_preexec_hook 2>/dev/null || true
  add-zsh-hook -d precmd _lx_precmd_hook 2>/dev/null || true
  add-zsh-hook preexec _lx_preexec_hook
  add-zsh-hook precmd _lx_precmd_hook
fi

_lx_run() {{
  LX_LAST_CMD="$_LX_LAST_CMD" LX_LAST_EXIT="$_LX_LAST_EXIT" "{bin_path}" "$@"
  local _rc=$?
  if [ $_rc -eq 0 ] && {{ [ "${{1:-}}" = "--hotkey" ] || [ "${{1:-}}" = "-k" ] || [ "${{1:-}}" = "--bind" ]; }}; then
    [ -f "$HOME/.local/share/lx/hotkeys.sh" ] && . "$HOME/.local/share/lx/hotkeys.sh"
  fi
  return $_rc
}}
alias lx='noglob _lx_run'

_lx_zle_explain() {{
  if [[ -z "${{BUFFER// /}}" ]]; then
    zle -M "💡 lx: 先敲命令（或半截前缀 / Shell 符号 / 中文需求）再按快捷键即可内联拆解（lx --hotkey 可改键）"
    return 0
  fi
  zle -I
  LX_FORCE_COLOR=1 LX_LAST_CMD="$_LX_LAST_CMD" LX_LAST_EXIT="$_LX_LAST_EXIT" "{bin_path}" --inline "$BUFFER" </dev/null
  zle reset-prompt
}}
zle -N _lx_zle_explain

if [ -f "$HOME/.local/share/lx/hotkeys.sh" ]; then
  . "$HOME/.local/share/lx/hotkeys.sh"
else
  bindkey '\eh' _lx_zle_explain
  bindkey '\eH' _lx_zle_explain
  bindkey '^G' _lx_zle_explain
  bindkey '\e/' _lx_zle_explain
  _LX_ZSH_BOUND_KEYS='\eh \eH ^G \e/'
fi
"#
    )
}

pub fn generate_bash_init(lx_bin: Option<&str>) -> String {
    let bin_path = lx_bin.map(|s| s.to_string()).unwrap_or_else(detect_lx_bin);
    format!(
        r#"# 简单终端 (easy-terminal / lx) — Bash 内联集成 (eval "$(lx init bash)")
export PATH="$HOME/.local/bin:$PATH"

# 自动关闭 GNOME 终端对 Alt+H 菜单助记符的拦截
if [ -n "${{DBUS_SESSION_BUS_ADDRESS:-}}" ] && command -v gsettings >/dev/null 2>&1; then
  gsettings set org.gnome.Terminal.Legacy.Settings menu-accelerator-enabled false 2>/dev/null || true
fi

_LX_LAST_CMD=""
_LX_LAST_EXIT=0

_lx_bash_capture_last() {{
  local _rc=$?
  local _raw
  _raw=$(HISTTIMEFORMAT= builtin history 1 2>/dev/null | sed 's/^ *[0-9]* *//')
  case "$_raw" in
    ""|lx|lx\ *) ;;
    *)
      _LX_LAST_CMD="$_raw"
      _LX_LAST_EXIT=$_rc
      ;;
  esac
}}

if [[ ";${{PROMPT_COMMAND:-}};" != *";_lx_bash_capture_last;"* ]]; then
  if [ -n "${{PROMPT_COMMAND:-}}" ]; then
    PROMPT_COMMAND="_lx_bash_capture_last; ${{PROMPT_COMMAND}}"
  else
    PROMPT_COMMAND="_lx_bash_capture_last"
  fi
fi

lx() {{
  LX_LAST_CMD="$_LX_LAST_CMD" LX_LAST_EXIT="$_LX_LAST_EXIT" "{bin_path}" "$@"
  local _rc=$?
  if [ $_rc -eq 0 ] && {{ [ "${{1:-}}" = "--hotkey" ] || [ "${{1:-}}" = "-k" ] || [ "${{1:-}}" = "--bind" ]; }}; then
    [ -f "$HOME/.local/share/lx/hotkeys.sh" ] && . "$HOME/.local/share/lx/hotkeys.sh"
  fi
  return $_rc
}}

_lx_bash_explain() {{
  if [[ -z "${{READLINE_LINE// /}}" ]]; then
    printf "\n  \033[1;33m💡 lx:\033[0m 先敲命令（或半截前缀 / Shell 符号 / 中文需求）再按快捷键即可内联拆解（lx --hotkey 可改键）\n"
    return 0
  fi
  LX_FORCE_COLOR=1 LX_LAST_CMD="$_LX_LAST_CMD" LX_LAST_EXIT="$_LX_LAST_EXIT" "{bin_path}" --inline "$READLINE_LINE" </dev/null
}}

case "$-" in
  *i*)
    if [ -f "$HOME/.local/share/lx/hotkeys.sh" ]; then
      . "$HOME/.local/share/lx/hotkeys.sh"
    else
      bind -x '"\eh": _lx_bash_explain'
      bind -x '"\eH": _lx_bash_explain'
      bind -x '"\C-g": _lx_bash_explain'
      bind -x '"\e/": _lx_bash_explain'
      _LX_BASH_BOUND_KEYS='\eh \eH \C-g \e/'
    fi
    ;;
esac
"#
    )
}
