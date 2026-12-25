//! Shell integration code generator for `lx-en init zsh` and `lx-en init bash`.

use std::env;

use crate::store::home_dir;

pub fn detect_lx_bin() -> String {
    if let Ok(exe) = env::current_exe() {
        if exe.exists() {
            return exe.to_string_lossy().to_string();
        }
    }
    let default = home_dir().join(".local").join("bin").join("lx-en");
    if default.exists() {
        return default.to_string_lossy().to_string();
    }
    "lx-en".to_string()
}

pub fn generate_zsh_init(lx_bin: Option<&str>) -> String {
    let bin_path = lx_bin.map(|s| s.to_string()).unwrap_or_else(detect_lx_bin);
    format!(
        r#"# Easy Terminal shell integration
export PATH="$HOME/.local/bin:$PATH"


# Remember the last command and exit status
typeset -g _LX_EN_LAST_CMD=""
typeset -g _LX_EN_LAST_EXIT=0
typeset -g _LX_EN_PENDING_CMD=""

_lxen_preexec_hook() {{
  local _cmd="$1"
  case "$_cmd" in
    lx-en|lx-en\ *|noglob\ _lxen_run*) ;;
    *) _LX_EN_PENDING_CMD="$_cmd" ;;
  esac
}}

_lxen_precmd_hook() {{
  local _rc=$?
  if [ -n "$_LX_EN_PENDING_CMD" ]; then
    _LX_EN_LAST_CMD="$_LX_EN_PENDING_CMD"
    _LX_EN_LAST_EXIT=$_rc
    _LX_EN_PENDING_CMD=""
  fi
}}

autoload -Uz add-zsh-hook 2>/dev/null || true
if (( $+functions[add-zsh-hook] )); then
  add-zsh-hook -d preexec _lxen_preexec_hook 2>/dev/null || true
  add-zsh-hook -d precmd _lxen_precmd_hook 2>/dev/null || true
  add-zsh-hook preexec _lxen_preexec_hook
  add-zsh-hook precmd _lxen_precmd_hook
fi

_lxen_run() {{
  LX_EN_LAST_CMD="$_LX_EN_LAST_CMD" LX_EN_LAST_EXIT="$_LX_EN_LAST_EXIT" "{bin_path}" "$@"
  local _rc=$?
  if [ $_rc -eq 0 ] && {{ [ "${{1:-}}" = "--hotkey" ] || [ "${{1:-}}" = "-k" ] || [ "${{1:-}}" = "--bind" ]; }}; then
    [ -f "$HOME/.local/share/lx-en/hotkeys.sh" ] && . "$HOME/.local/share/lx-en/hotkeys.sh"
  fi
  return $_rc
}}
alias lx-en='noglob _lxen_run'

_lxen_zle_explain() {{
  if [[ -z "${{BUFFER// /}}" ]]; then
    zle -M "💡 lx-en: Type a command first. Change shortcuts with lx-en --hotkey."
    return 0
  fi
  zle -I
  LX_EN_FORCE_COLOR=1 LX_EN_LAST_CMD="$_LX_EN_LAST_CMD" LX_EN_LAST_EXIT="$_LX_EN_LAST_EXIT" "{bin_path}" --inline "$BUFFER" </dev/null
  zle reset-prompt
}}
zle -N _lxen_zle_explain

if [ -f "$HOME/.local/share/lx-en/hotkeys.sh" ]; then
  . "$HOME/.local/share/lx-en/hotkeys.sh"
else
  bindkey '\ek' _lxen_zle_explain
  bindkey '\eK' _lxen_zle_explain
  _LX_EN_ZSH_BOUND_KEYS='\ek \eK'
fi
"#
    )
}

pub fn generate_bash_init(lx_bin: Option<&str>) -> String {
    let bin_path = lx_bin.map(|s| s.to_string()).unwrap_or_else(detect_lx_bin);
    format!(
        r#"# Easy Terminal shell integration
export PATH="$HOME/.local/bin:$PATH"


_LX_EN_LAST_CMD=""
_LX_EN_LAST_EXIT=0

_lxen_bash_capture_last() {{
  local _rc=$?
  local _raw
  _raw=$(HISTTIMEFORMAT= builtin history 1 2>/dev/null | sed 's/^ *[0-9]* *//')
  case "$_raw" in
    ""|lx-en|lx-en\ *) ;;
    *)
      _LX_EN_LAST_CMD="$_raw"
      _LX_EN_LAST_EXIT=$_rc
      ;;
  esac
}}

if [[ ";${{PROMPT_COMMAND:-}};" != *";_lxen_bash_capture_last;"* ]]; then
  if [ -n "${{PROMPT_COMMAND:-}}" ]; then
    PROMPT_COMMAND="_lxen_bash_capture_last; ${{PROMPT_COMMAND}}"
  else
    PROMPT_COMMAND="_lxen_bash_capture_last"
  fi
fi

lx-en() {{
  LX_EN_LAST_CMD="$_LX_EN_LAST_CMD" LX_EN_LAST_EXIT="$_LX_EN_LAST_EXIT" "{bin_path}" "$@"
  local _rc=$?
  if [ $_rc -eq 0 ] && {{ [ "${{1:-}}" = "--hotkey" ] || [ "${{1:-}}" = "-k" ] || [ "${{1:-}}" = "--bind" ]; }}; then
    [ -f "$HOME/.local/share/lx-en/hotkeys.sh" ] && . "$HOME/.local/share/lx-en/hotkeys.sh"
  fi
  return $_rc
}}

_lxen_bash_explain() {{
  if [[ -z "${{READLINE_LINE// /}}" ]]; then
    printf "\n  \033[1;33m💡 lx-en:\033[0m Type a command first. Change shortcuts with lx-en --hotkey.\n"
    return 0
  fi
  LX_EN_FORCE_COLOR=1 LX_EN_LAST_CMD="$_LX_EN_LAST_CMD" LX_EN_LAST_EXIT="$_LX_EN_LAST_EXIT" "{bin_path}" --inline "$READLINE_LINE" </dev/null
}}

case "$-" in
  *i*)
    if [ -f "$HOME/.local/share/lx-en/hotkeys.sh" ]; then
      . "$HOME/.local/share/lx-en/hotkeys.sh"
    else
      bind -x '"\ek": _lxen_bash_explain'
      bind -x '"\eK": _lxen_bash_explain'
      _LX_EN_BASH_BOUND_KEYS='\ek \eK'
    fi
    ;;
esac
"#
    )
}
