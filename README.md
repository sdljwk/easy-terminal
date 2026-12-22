# 简单终端 (easy-terminal)

> **专门为中文学习者设计的终端命令英文词源助记助手**（命令行入口：`lx`）

告别死记硬背 Linux 与云计算命令！**简单终端**全程采用**纯终端内联**方式（无分屏、无全屏 TUI 接管），用 **英文原词词根高亮 + 中文释义 + 大小写规律 + 实战示例 + 历史冷知识 + Shell 符号拆解**，让你看懂每一条命令为什么这样写。

## 适用人群

- **中文母语的 Linux / 运维 / 云计算学习者**：经常记不住 `-xzvf`、`ss -tulpn`、`virsh`、`kubectl` 等参数组合的由来
- **希望保持原生终端节奏的开发者**：敲命令中途按一下快捷键就能在下方原地弹出完整中文卡片，不用切浏览器、不用开分屏

## 核心特性

- **详细词源卡片（含单命令内联弹窗）**：
  - 正向拆解：`lx tar -xzvf`、`lx kubectl get pods -A -o wide`、`lx virsh list --all`
  - 单独查命令（如 `ls`）：自动展示前 5 个**高频必背参数词根**
  - 带参数查询：逐字母拆解并高亮英文词根、标注大小写规律、2–3 个中文实战示例与一句词源冷知识
  - `chmod` 权限动态解析：`lx chmod 755`、`lx chmod u+x`
  - 高危操作红牌预警：`rm -rf`、`chmod 777`、`kill -9`、`dd of=/dev/...`、`virsh undefine --remove-all-storage`、`kubectl delete -A`、`docker system prune -a`、`terraform destroy`、`iptables -F`
- **Shell 符号与重定向拆解**：自动识别管道、重定向、控制符、变量展开与历史符号（`|`、`|&`、`&&`、`||`、`2>&1`、`&>/dev/null`、`<<<`、`<<`、`${VAR:-default}`、`$(...)`、`!!`、`$?`），也支持单独查询 `lx '2>&1'`。
- **中文反查 + 内联编号速选**：`lx 查端口占用`、`lx 虚拟机`、`lx 逻辑卷扩容`，纯滚动终端输出，输入编号即可原地展开完整拆解。
- **快捷键即时弹出**：敲命令中途按 `Alt+H`（备用 `Ctrl+G` / `Alt+/`），保留当前输入行并在下方弹出完整卡片；用 `lx --hotkey` 可随时修改并在当前终端热生效。
- **历史联动与排查**：
  - `lx --last`：直接拆解上一条执行过的 Shell 命令
  - `lx --save-last [--local]`：收藏上一条命令到个人词库（加 `--local` 写入当前项目 `.lx.json`）
  - `lx --fix`：读取上一条命令与退出码，内联给出常见故障排查建议
- **模块化词包与项目级词库**：
  - 内置 `core`（90 条 Linux 核心命令）与 `cloud`（38 条 KVM / Docker / K8s / 网络 / 存储 / IaC 命令）
  - `lx --packs` 查看 / 启停词包
  - 自动向上查找最近的 `.lx.json`（截至 `.git` 根目录）并高优先级合并
- **自定义词库 & 个人生词本**：
  - `lx --add` / `--edit` / `--del` / `--custom` / `--export` / `--import`
  - `lx -b` 查看高频生词榜，`lx -q` 随机词源闪卡抽查
- **零依赖单文件打包**：`python3 scripts/build_zipapp.py` 生成独立可执行文件 `dist/lx`（内置全部 JSON 词包，纯 Python 标准库）。

## 快速安装

```bash
git clone <你的仓库地址> easy-terminal
cd easy-terminal
bash install.sh
source ~/.zshrc   # Bash 用户执行 source ~/.bashrc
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
├── uninstall.sh         # 卸载脚本
└── LICENSE              # MIT 开源协议
```

## 作者与协议

- **作者**：米第海文（`sdljwk@gmail.com`）
- **开源协议**：[MIT License](./LICENSE)
