# 简单终端 (easy-terminal)

> **专门为中文学习者设计的终端命令英文词源助记助手**（命令行入口：`lx`）

告别死记硬背 Linux 与云计算命令！**简单终端**全程采用**纯终端内联**方式（无分屏、无全屏 TUI 接管），用 **英文原词词根高亮 + 中文释义 + 大小写规律 + 实战示例 + 历史冷知识 + Shell 符号拆解**，让你看懂每一条命令为什么这样写。

## 2.2.0 新增内容

新增 Shell 内置命令、SSH、系统诊断、性能监控、游戏兼容、图形诊断、文件与备份七个词包。用 `lx --packs` 查看。

```sh
lx SSH
lx --abbr pid
lx /usr
lx --error 'bash: ./app: Permission denied'
lx docker run -v
lx docker compose down -v
```

大写缩写直接查含义，小写 `ssh` 仍然查询命令。可用 `--dir /var/log` 查询目录，或给完整报错加引号查询。参数规则匹配紧跟命令名的子命令，前置全局选项可能使结果回退到通用解释。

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
  - 内置 12 个词包，共 356 条命令。
  - `lx --packs` 查看 / 启停词包
  - 自动向上查找最近的 `.lx.json`（截至 `.git` 根目录）并高优先级合并
- **自定义词库 & 个人生词本**：
  - `lx --add` / `--edit` / `--del` / `--custom` / `--export` / `--import`
  - `lx -b` 查看高频生词榜，`lx -q` 随机词源闪卡抽查
- **Rust 单文件构建**。词包在编译时嵌入程序。

## 中文版构建与安装

在仓库根目录执行以下命令，需要 Rust 和 Cargo。

```sh
cargo test
cargo build --release
install -Dm755 target/release/lx "$HOME/.local/bin/lx"
export PATH="$HOME/.local/bin:$PATH"
lx --help
```

## 查询示例

```sh
lx tar -xzvf archive.tar.gz
lx 'ps aux | grep nginx 2>&1'
lx chmod 755
lx 查端口占用
lx --packs
```

整条管道要用单引号包住，避免当前 Shell 执行其中的操作。示例仅供学习，风险提示只能识别部分写法。

## 快捷键与词库

Zsh 使用 `eval "$(lx init zsh)"`，Bash 使用 `eval "$(lx init bash)"`。输入命令后按 Alt+H 查看解释。原版集成可能调整 GNOME 终端菜单快捷键设置。

生词本和词库默认存放在 `~/.local/share/lx`，项目词库使用 `.lx.json`。请勿输入含密码或令牌的命令。原版查询未收录内容时可能调用本机程序的帮助或已安装的 AI 工具。

## 版本目录

根目录的 Rust 项目构建中文版。独立的[英文版](english/README.md)位于 `english/`，拥有自己的构建清单、词库和配置。旧版 Python 实现保留在 `src/lx/`。

## 作者与协议

- **作者**：米第海文（`sdljwk@gmail.com`）
- **开源协议**：[MIT License](./LICENSE)
