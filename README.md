# 简单终端 (easy-terminal)

**纯终端内联**的 Linux & 云计算命令英文词源助记助手（命令行入口：`lx`）。
零第三方依赖、零分屏接管、离线词库优先，用英文原词 + 中文释义 + Shell 符号拆解记住每一条命令。

## 核心特性

- **正向词源拆解**：`lx tar -xzvf`、`lx kubectl get pods -A -o wide`，逐字母高亮英文词根、大小写规律、示例、历史冷知识与高危红牌预警。
- **Shell 符号与重定向拆解**：自动识别管道、重定向、控制符、变量展开与历史符号（`|`、`|&`、`&&`、`||`、`2>&1`、`&>/dev/null`、`<<<`、`${VAR:-default}`、`!!`、`$?`），也支持单独查询 `lx '2>&1'`。
- **中文反查 + 内联编号速选**：`lx 查端口占用`、`lx 虚拟机`，纯滚动终端输出，输入编号即可直接展开详情（无分屏 TUI / 无 fzf 接管）。
- **快捷键即时弹出**：敲命令中途按 `Alt+H`（备用 `Ctrl+G` / `Alt+/`，可用 `lx --hotkey` 随时修改并当前终端热生效），保留当前输入行，在下方弹出解释卡片。
- **历史联动**：
  - `lx --last`：直接拆解上一条执行过的 Shell 命令
  - `lx --save-last [--local]`：一键收藏上一条命令到个人词库（加 `--local` 写入当前项目 `.lx.json`）
  - `lx --fix`：读取上一条命令与退出码，内联给出常见故障排查建议
- **模块化词包与项目级词库**：
  - 内置 `core`（90+ Linux 核心命令）与 `cloud`（38+ KVM/Docker/K8s/网络/存储/IaC 命令）
  - `lx --packs` 查看 / 启停词包
  - 自动向上查找最近的 `.lx.json`（截至 `.git` 根目录）并高优先级合并
- **自定义词库 & 个人生词本**：
  - `lx --add` / `--edit` / `--del` / `--custom` / `--export` / `--import`
  - `lx -b` 查看高频生词榜，`lx -q` 随机词源闪卡抽查
- **零依赖单文件打包**：`python3 scripts/build_zipapp.py` 生成独立可执行文件 `dist/lx`（内置全部 JSON 词包）。

## 快速安装

```bash
git clone <你的仓库地址> easy-terminal
cd easy-terminal
bash install.sh
source ~/.zshrc   # 或 source ~/.bashrc
```

## 开发与测试

```bash
make test    # 运行全部单元测试
make build   # 构建单文件 dist/lx
make install # 构建并安装到 ~/.local/bin/lx
```

## 目录结构

```text
easy-terminal/
├── src/lx/
│   ├── cli.py           # CLI 主调度与内联交互
│   ├── parser.py        # 管道拆分、参数展开、高危检测、故障诊断与 AI 兜底
│   ├── renderer.py      # ANSI 圆角卡片与 CJK 换行排版
│   ├── shell_syntax.py  # Shell 符号/重定向/变量展开拆解
│   ├── shell_init.py    # lx init zsh / bash 生成器
│   ├── hotkeys.py       # 快捷键解析与热重绑
│   └── store.py         # 词包加载、.lx.json 发现、自定义词库、生词本与历史读取
├── packs/
│   ├── core.json        # Linux 核心词包
│   └── cloud.json       # 云计算与虚拟化词包
├── scripts/
│   └── build_zipapp.py  # 单文件可执行包构建脚本
├── tests/test_lx.py     # 单元测试
├── install.sh           # 一键安装脚本
└── uninstall.sh         # 卸载脚本
```
