#!/usr/bin/env bash
# 简单终端 (easy-terminal / lx) — 全功能手动/自动录屏演示脚本
# 用法:
#   bash ~/Projects/easy-terminal/scripts/demo.sh                     # 手动挡（默认，按回车推进每一幕，适合录屏）
#   bash ~/Projects/easy-terminal/scripts/demo.sh --auto              # 自动挡（按预设停顿自动播放）
#   bash ~/Projects/easy-terminal/scripts/demo.sh --logo /path/to.png # 指定角色原图渲染高清彩色字符画 Logo

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LX_BIN="${LX_BIN:-$HOME/.local/bin/lx}"
if ! command -v "$LX_BIN" >/dev/null 2>&1; then
  if command -v lx >/dev/null 2>&1; then
    LX_BIN="$(command -v lx)"
  else
    echo "错误: 未找到 lx 可执行文件（$LX_BIN），请先运行 bash install.sh" >&2
    exit 1
  fi
fi

# 默认手动挡，录屏节奏完全由你自己掌控
STEP_MODE=1
LOGO_PATH=""
while [ $# -gt 0 ]; do
  case "$1" in
    --auto)
      STEP_MODE=0
      shift
      ;;
    --step)
      STEP_MODE=1
      shift
      ;;
    --logo)
      LOGO_PATH="${2:-}"
      shift 2
      ;;
    *)
      shift
      ;;
  esac
done
FAST_MODE="${LX_DEMO_FAST:-0}"

# 使用独立临时数据目录，不污染你真实的生词本、自定义词库与快捷键配置
DEMO_DATA_DIR="$(mktemp -d -t lx_demo_XXXXXX)"
export LX_DATA_DIR="$DEMO_DATA_DIR"
export LX_FORCE_COLOR=1
trap 'rm -rf "$DEMO_DATA_DIR"' EXIT

# 颜色常量
C_RESET='\033[0m'
C_BOLD='\033[1m'
C_DIM='\033[2m'
C_CYAN='\033[1;36m'
C_GREEN='\033[1;32m'
C_YELLOW='\033[1;33m'
C_MAGENTA='\033[1;35m'

sleep_s() {
  local dur="$1"
  if [ "$FAST_MODE" = "1" ]; then
    return 0
  fi
  sleep "$dur"
}

pause_beat() {
  local dur="${1:-2.2}"
  if [ "$FAST_MODE" = "1" ]; then
    return 0
  fi
  if [ "$STEP_MODE" = "1" ]; then
    printf "\n${C_DIM}  ⏎ 按回车继续下一幕...${C_RESET}"
    read -r _ || true
    printf "\r\033[K"
  else
    sleep "$dur"
  fi
}

type_line() {
  local text="$1"
  local delay="${2:-0.035}"
  if [ "$FAST_MODE" = "1" ]; then
    printf "%s" "$text"
    return 0
  fi
  local i=0
  local len="${#text}"
  while [ "$i" -lt "$len" ]; do
    printf "%s" "${text:$i:1}"
    sleep "$delay"
    i=$((i + 1))
  done
}

banner() {
  local num="$1"
  local title="$2"
  local subtitle="${3:-}"
  clear
  printf "\n"
  printf " ${C_CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${C_RESET}\n"
  printf "  ${C_YELLOW}%s${C_RESET}  ${C_BOLD}%s${C_RESET}\n" "$num" "$title"
  if [ -n "$subtitle" ]; then
    printf "  ${C_DIM}%s${C_RESET}\n" "$subtitle"
  fi
  printf " ${C_CYAN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${C_RESET}\n\n"
  sleep_s 0.45
}

prompt_run() {
  local display_cmd="$1"
  local wait_after="${2:-2.6}"
  shift 2
  printf "${C_GREEN}➜${C_RESET} ${C_CYAN}easy-terminal${C_RESET} "
  type_line "$display_cmd" 0.03
  sleep_s 0.25
  printf "\n"
  "$@"
  pause_beat "$wait_after"
}

# ==================== 🎬 开场：上方角色 Logo + 下方居中对齐信息栏 ====================

clear
python3 "$SCRIPT_DIR/render_intro.py" "${LOGO_PATH:-}"
pause_beat 3.0

# 0. 第一幕：项目总览与全部命令列表
banner "00 / 11" "项目介绍与全部命令总览" "专门为中文学习者设计的纯终端内联词源助记助手 · 按 Alt+H 可覆盖绝大多数查询场景"
prompt_run "lx --help" 3.8 "$LX_BIN" --help

# 1. 快捷键即时弹出（完整卡片）
banner "01 / 11" "敲命令中途按快捷键 → 原地弹出完整词源卡片" "不切浏览器、不开分屏，保留当前输入行"
printf "${C_GREEN}➜${C_RESET} ${C_CYAN}easy-terminal${C_RESET} "
type_line "ls" 0.08
sleep_s 0.35
printf "   ${C_YELLOW}⌨ [按下 Alt+H / Ctrl+G]${C_RESET}\n"
sleep_s 0.3
"$LX_BIN" --inline ls
pause_beat 3.2

# 2. 正向逐字母拆解 + 权限位解析
banner "02 / 11" "正向拆解参数词根 + chmod 权限动态翻译" "再也不用死记硬背 -xzvf 和 755"
prompt_run "lx tar -xzvf" 2.8 "$LX_BIN" tar -xzvf
clear
banner "02 / 11" "chmod 数字/符号权限动态翻译" "每一位数字自动拆解为 u / g / o 对应权限"
prompt_run "lx chmod 755" 2.5 "$LX_BIN" chmod 755

# 3. 云计算扩展词包
banner "03 / 11" "内置云计算扩展词包（KVM / Docker / Kubernetes）" "一条命令拆解云原生高频操作"
prompt_run "lx kubectl get pods -A -o wide" 2.8 "$LX_BIN" kubectl get pods -A -o wide

# 4. 高危操作红牌预警
banner "04 / 11" "高危破坏性命令醒目红牌预警" "只做解释绝不执行，避免误删数据与虚拟机磁盘"
prompt_run "lx 'virsh undefine vm1 --remove-all-storage'" 2.8 "$LX_BIN" "virsh undefine vm1 --remove-all-storage"

# 5. Shell 符号与重定向拆解
banner "05 / 11" "Shell 管道、重定向与特殊变量自动拆解" "连 2>&1、&&、$? 的英文含义也一并讲清楚"
prompt_run "lx 'ps aux | grep nginx 2>&1 && echo \$?'" 3.2 "$LX_BIN" 'ps aux | grep nginx 2>&1 && echo $?'
clear
banner "05 / 11" "也可以单独查询任意 Shell 符号" "覆盖 2>&1、&>/dev/null、<<<、\${VAR:-default}、!! 等"
prompt_run "lx '2>&1'" 2.2 "$LX_BIN" '2>&1'

# 6. 中文反查 + 内联编号速选
banner "06 / 11" "中文需求反查 + 内联编号速选" "纯滚动终端列表，输入编号即可原地展开详情"
printf "${C_GREEN}➜${C_RESET} ${C_CYAN}easy-terminal${C_RESET} "
type_line "lx 查端口占用" 0.06
sleep_s 0.35
printf "\n"
"$LX_BIN" --inline 查端口占用
if [ "$STEP_MODE" = "1" ] && [ "$FAST_MODE" != "1" ]; then
  printf "\n${C_DIM}  ⏎ 按回车演示输入编号 4 展开 ss...${C_RESET}"
  read -r _ || true
  printf "\r\033[K"
else
  sleep_s 1.6
fi
printf "${C_DIM}  输入编号 [1-6] 查看完整词源拆解（回车跳过）> ${C_RESET}"
type_line "4" 0.1
sleep_s 0.35
printf "\n"
"$LX_BIN" ss
pause_beat 2.8

# 7. 半截前缀联想
banner "07 / 11" "半截前缀联想：只记得开头几个字母也能查" "敲 chm 后按 Alt+H / Ctrl+G"
printf "${C_GREEN}➜${C_RESET} ${C_CYAN}easy-terminal${C_RESET} "
type_line "chm" 0.09
sleep_s 0.35
printf "   ${C_YELLOW}⌨ [按下 Alt+H]${C_RESET}\n"
sleep_s 0.25
"$LX_BIN" --inline chm
pause_beat 2.5

# 8. 历史联动与故障排查
banner "08 / 11" "Shell 历史联动：--fix 诊断上一条失败命令" "自动读取上一条命令与退出码，原地给排查建议"
printf "${C_GREEN}➜${C_RESET} ${C_CYAN}easy-terminal${C_RESET} "
type_line "docker ps" 0.05
printf "\n${C_DIM}  (模拟上一条命令以退出码 exit 1 失败)${C_RESET}\n\n"
sleep_s 0.4
LX_LAST_CMD="docker ps" LX_LAST_EXIT=1 prompt_run "lx --fix" 3.0 "$LX_BIN" --fix

# 9. 模块化词包 + 自定义词库
banner "09 / 11" "模块化词包 & 自定义词库（支持项目级 .lx.json）" "团队常用命令一键收录，覆盖内置词条"
prompt_run "lx --packs" 2.2 "$LX_BIN" --packs
prompt_run 'lx --add mydemo --en "[M]y [D]emo" --zh "演示专用命令" --flag "-r:run:运行演示" --example "mydemo -r::跑一次演示"' 1.6 \
  "$LX_BIN" --add mydemo --en "[M]y [D]emo" --zh "演示专用命令" --flag "-r:run:运行演示" --example "mydemo -r::跑一次演示"
prompt_run "lx mydemo -r" 2.4 "$LX_BIN" mydemo -r

# 10. 动态快捷键热切换
banner "10 / 11" "快捷键冲突？一行命令当前终端热生效" "支持预设与自定义按键，自动保护 Ctrl+C 等核心键"
prompt_run "lx --hotkey alt+k" 1.6 "$LX_BIN" --hotkey alt+k
prompt_run "lx --hotkey show" 1.6 "$LX_BIN" --hotkey show
prompt_run "lx --hotkey reset" 1.6 "$LX_BIN" --hotkey reset

# 11. 个人命令生词本 & 闪卡抽查
banner "11 / 11" "个人命令生词本 & 词源闪卡抽查" "自动记录查过的高频命令，碎片时间巩固记忆"
prompt_run "lx -b" 2.4 "$LX_BIN" -b
prompt_run "lx -q" 2.4 bash -c "printf '\n' | \"$LX_BIN\" -q"

# ==================== 🎬 片尾 ====================
clear
python3 "$SCRIPT_DIR/render_intro.py" "${LOGO_PATH:-}"
pause_beat 2.5
