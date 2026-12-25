<div align="center">
  <img src="src-tauri/icons/icon.png" width="128" height="128" alt="Qterm 软件图标">
  <h1>Qterm</h1>
  <p>面向远程 AI 开发的开源 SSH 工作台</p>
  <p>简体中文 · <a href="README.en.md">English</a></p>
  <p>
    <a href="https://github.com/qiubai-lab/Qterm/releases/latest"><img src="https://img.shields.io/github/v/release/qiubai-lab/Qterm?logo=github" alt="最新版本"></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/qiubai-lab/Qterm" alt="许可证"></a>
    <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey" alt="支持平台">
  </p>
  <p>
    <a href="https://qiubai-lab.github.io/Qterm/">官网</a> ·
    <a href="https://qiubai-lab.github.io/Qterm/demo/">在线体验</a> ·
    <a href="https://qiubai-lab.github.io/Qterm/download/">安装</a>
  </p>
</div>

## 🌠 界面预览

![Qterm 工作台：远程终端、本地终端、文件编辑、网络转发与文件浏览](site/public/screenshots/workspace.png)

将本地终端、SSH 会话、文件、Git 与网络转发组织在同一个可持久化、可自由拆分的工作区中。

## 🧭 快速上手

无需安装，先通过[在线体验](https://qiubai-lab.github.io/Qterm/demo/)探索工作区与分屏操作；准备连接自己的服务器时，查看[安装指南](https://qiubai-lab.github.io/Qterm/download/)。

- **连接与运行**：[通过 SSH 使用 Claude Code / Codex](https://qiubai-lab.github.io/Qterm/guides/remote-ai/)
- **提供上下文**：[粘贴截图与文件给远程 Agent](https://qiubai-lab.github.io/Qterm/guides/remote-agent-files/)
- **检查结果**：[审阅远程 Git 变更](https://qiubai-lab.github.io/Qterm/guides/remote-git/)

演示使用虚构数据，不连接真实服务器或建立隧道。可运行 `pnpm dev:demo` 在本地体验；支持范围与 GitHub Pages 发布方式见[浏览器演示说明](docs/browser-demo.md)。

## 🤖 为远程 AI 开发优化

Qterm 不内置 AI 模型或专属 Agent，而是面向在 SSH 服务器中运行 Codex、Claude Code 等 CLI Agent 的开发方式优化宿主体验。终端、文件和 Git 都直接作用于同一台远程主机，项目无需先下载到本机。

- **本机文件与图片一键交给远程 Agent**：在远程终端粘贴从 Explorer、Finder 或 Linux 文件管理器复制的文件、文件夹或截图时，Qterm 会通过当前 SSH 会话安全暂存到服务器，并把远端绝对路径插入 CLI 输入区；上传过程可查看进度和取消，不会自动执行命令。
- **自动跟随 Agent 所在目录**：OSC 7 Shell 集成跟踪终端当前目录。可从正在工作的远程终端直接打开同一目录的 Files 或 Git Block，减少重复输入路径和切换连接。
- **远程文件直接查看与编辑**：SFTP Files Block 支持目录浏览、上传下载、文本编辑和预览，可与 Agent 会话并排放置，检查生成结果或补充上下文时无需离开工作台。
- **本机与远程仓库使用同一套 Git 工作流**：Git Block 可直接连接 SSH 仓库，查看工作区与暂存区、逐文件预览差异、选择性暂存和提交，并处理分支、同步、合并与冲突。
- **长任务上下文保持稳定**：Workspace 切换、Block 分割和连接上下文继承让终端输出、文件视图与仓库状态保持在各自工作环境中，适合同时推进多个远程项目。

一个典型流程是：通过 SSH Agent 或加密凭证连接服务器，在 Terminal Block 中启动 CLI Agent；将需求截图或本机资料直接粘贴为远端路径；从当前目录打开 Files 与 Git Block；最后在 Qterm 内审阅 Agent 产生的差异、解决冲突并完成提交与同步。

## 📥 安装

新桌面构建使用 GPUI，首期提供 **macOS Apple Silicon** 的 ZIP 和 **Windows x64** 的 ZIP、MSI。请从 [GitHub Releases](https://github.com/qiubai-lab/Qterm/releases) 选择 `Qterm-GPUI-` 开头的文件，按[安装说明](desktop-gpui/README.md)校验和启动。分支测试产物见[构建和发布](docs/release.md)。

以下 Homebrew、DMG、NSIS 和 Linux 桌面包说明适用于旧版 Tauri。旧版可在[历史版本](https://github.com/qiubai-lab/Qterm/releases)中查找。

### macOS

推荐通过 Homebrew 安装，cask 会自动处理未公证应用的隔离属性，打开时不会触发 Gatekeeper"已损坏"提示：

```bash
brew tap qiubai-lab/tap

# Homebrew 6.0+ 需要的一次性确认
brew trust qiubai-lab/tap

brew install --cask qterm
```

后续升级与卸载：

```bash
brew update                        # 先更新第三方 tap（tap 不走官方 API，不会自动同步）
brew upgrade --cask qterm          # 升级到新版本

brew uninstall --cask qterm        # 卸载（保留配置与数据）
brew uninstall --cask --zap qterm  # 卸载并清理全部配置、缓存与应用数据

brew untap qiubai-lab/tap          # 卸载后如不再需要，可移除 tap
```

也可以从 [Releases](https://github.com/qiubai-lab/Qterm/releases/latest) 直接下载 dmg（Apple Silicon 选 `Qterm_*_aarch64.dmg`，Intel 选 `Qterm_*_x86_64.dmg`），打开后将 Qterm 拖入「应用程序」。由于应用未经过 Apple 公证，通过浏览器下载的 dmg 会带有隔离属性，首次打开若提示"Qterm 已损坏，无法打开"，在终端执行一次即可正常使用：

```bash
xattr -cr /Applications/Qterm.app
```

### Windows / Linux

从 [Releases](https://github.com/qiubai-lab/Qterm/releases/latest) 下载对应平台的安装包：Windows 使用 `.msi` 或 NSIS `.exe` 安装程序，Linux 使用 `.AppImage`、`.deb` 或 `.rpm`。

### 容器部署

Qterm Server 提供远程终端、文件、Git 和网络 API。镜像基于 Ubuntu 24.04，默认使用 root 和 host 网络。部署后在桌面端「服务环境」中连接，地址须匹配 `QTERM_PUBLIC_ORIGIN`。根路径返回 404，健康检查使用 `/healthz`。服务端无需浏览器、静态站点或 Node.js。

**一键部署（AMD64 Linux，已安装并可访问本机 Docker Engine 与支持 `up --wait` 的 Docker Compose v2 或更新版本）：**

```sh
curl -fsSL https://raw.githubusercontent.com/qiubai-lab/Qterm/main/scripts/install-server.sh | sh
```

脚本使用 `ghcr.io/qiubai-lab/qterm:latest`，在当前目录下创建 `qterm/`，自动检测主机 IPv4 地址并使用 `2654` 端口。它会创建 `data/`、`.server-secrets/password`、`.env` 和 `compose.yaml`，从系统随机源生成 **16 位字母数字登录密码**，写入权限为 `600` 的密码文件；容器健康检查通过后输出访问地址、登录密码、目录用途和管理命令。已有目录不会被覆盖，重复执行不会重置原密码。

公网/NAT、多网卡或域名访问时，请显式指定桌面端使用的服务器地址。环境变量要传给管道右侧的 `sh`：

```sh
curl -fsSL https://raw.githubusercontent.com/qiubai-lab/Qterm/main/scripts/install-server.sh | \
  QTERM_INSTALL_DIR=/opt/qterm \
  QTERM_PUBLIC_ORIGIN=http://192.168.1.10:1425 \
  QTERM_PORT=1425 sh
```

将示例 IP 替换为实际服务器地址，并确保当前用户可创建目标目录。还可设置 `QTERM_BIND_HOST`（默认 `0.0.0.0`）及 `QTERM_IMAGE`（仓库的其他标签或 digest）。访问地址必须与配置完全一致；HTTP 适用于受信任内网/VPN，公网请配置 HTTPS 反向代理。指定 HTTPS origin 不会自动安装证书或配置代理。服务登录密码与首次登录后设置的凭证库主密码相互独立。

部署文件与数据保存在指定目录中，后续在该目录执行 `docker compose logs -f qterm` 查看日志，执行 `docker compose pull && docker compose up -d --wait` 升级。启动失败时保留文件供排查和重试；不要重新运行安装脚本覆盖已有部署。

手动部署步骤与配置索引：

- [部署准备与配置参数](docs/container-deployment.md#1-准备部署文件)
- [案例一：内网 IP 直连 HTTP](docs/container-deployment.md#案例一内网-ip-直连-http)
- [案例二：域名 HTTPS 与同机 Nginx](docs/container-deployment.md#案例二域名-https-与同机-nginx)
- [从源码构建镜像](docs/container-deployment.md#3-从本地源码构建)
- [升级与回滚](docs/container-deployment.md#4-升级与回滚)、[数据备份与恢复](docs/container-deployment.md#5-数据备份与恢复)

## ✨ 功能特性

### Workspace 与终端

- **多 Workspace 工作台**：顶部标签直接代表独立工作环境，会话、布局与终端输出在切换后继续保留。
- **自由分割布局**：Terminal、Files、Git 与 Network Block 可以横向或纵向分割，并支持调整比例与重排。
- **本地与远程终端**：在同一界面中同时运行本机 shell 和 SSH 会话，终端尺寸变化会同步到底层 PTY。
- **剪贴板暂存粘贴**：本地终端可直接粘贴文件路径或将截图保存为临时 PNG；远程终端会通过 SFTP 暂存文件、目录或图片并粘贴服务器路径，同时保持文本优先、输入顺序和长文本确认语义。
- **会话保护**：支持手动锁定终端界面，也可配置应用内空闲自动锁定。

### OSC 7 终端目录跟踪说明

启用 OSC 7 终端目录跟踪后，Qterm 会在远程登录时识别 Shell，并向当前 SSH 会话注入临时 Hook，以便跟踪终端的当前目录。该 Hook 不会修改远程 `.bashrc`、`.zshrc`、Fish 配置、PowerShell Profile 或其他文件，关闭会话后即失效。

由于 Hook 通过远程交互式命令行注入，其初始化命令可能会被 Bash、Zsh、Fish 或 PowerShell 的历史机制记录；每次重新连接都可能新增一条记录。这是当前实现的已知限制，并不表示用户主动执行了该命令，也不表示 Qterm 在远程主机上安装了持久脚本。若不希望产生此类历史记录，可在“系统设置 → 高级”中关闭“OSC 7 终端目录跟踪”；关闭后 Qterm 将不再注入 Hook，也不会继续解析或显示 OSC 7 目录状态。已经写入的历史记录不会被 Qterm 自动删除。

### SSH 连接与凭证

- **集中管理连接**：保存主机、端口、用户名和认证偏好，并使用单层分组整理连接。
- **多种认证方式**：支持一次性密码、加密保存的密码、OpenSSH 私钥凭证和系统 SSH Agent。
- **严格主机密钥校验**：首次连接显示 SHA-256 指纹并要求确认；已信任主机的密钥发生变化时默认阻断。
- **加密凭证库**：通过 Argon2id 派生密钥，使用 AES-256-GCM 分项加密密码、私钥和口令；支持离线恢复密钥。

### 本机与远程 Git 工作台

- **上下文仓库打开**：从活动 Terminal 的 OSC 7 当前目录或 Files Block 的浏览路径打开 Git Block；也可使用统一目录选择器浏览本机或已连接的 SSH 主机。
- **变更审阅与安全操作**：区分工作区、暂存区和冲突状态，支持多选、逐文件暂存/取消暂存、差异预览和确认后丢弃未暂存更改；路径按字面值传递，避免特殊 pathspec 被误解释。
- **提交与同步建议**：根据当前快照提供单步的暂存、提交、Pull、Push 或发布分支主操作，保留选择性提交，不自动串联高影响 Git 操作。
- **分支与历史**：支持本地/远程分支切换与筛选、新建、重命名、安全删除、从分支或历史提交创建分支，以及提交图和提交文件差异查看。
- **合并与冲突处理**：合并前提供确认与安全检查；发生冲突时可在专用工作台中比较 Current/Incoming、编辑结果、逐文件保存并继续或中止合并。

### 文件与网络工具

- **SFTP 文件工作区**：Files Block 可独立连接本机或远程目标，支持目录浏览、排序、上传、下载、预览和文本编辑。
- **上下文联动**：可从终端当前目录打开文件工作区，同时保留独立的连接与会话生命周期。
- **网络转发**：Network Block 支持本地端口转发、远程端口转发和本地 SOCKS5 动态代理。
- **可迁移配置**：连接、凭证库和网络规则可以保存到用户指定的数据目录。

安全设计、信任边界与已知残余风险请阅读[安全模型](docs/security-model.md)。

## ⌨️ 常用操作

Qterm 只提供搜索当前终端和切换到指定 Workspace 两类工作台快捷键。为避免覆盖 Shell、vim 和 tmux 的控制键，macOS 使用 `Command`，Windows/Linux 使用 `Ctrl+Shift`。

| 操作 | 快捷键或手势 |
| --- | --- |
| 搜索当前终端输出 | macOS `⌘F`；Windows/Linux `Ctrl+Shift+F` |
| 切换到第 1–9 个 Workspace | macOS `⌘1` … `⌘9`；Windows/Linux `Ctrl+Shift+1` … `Ctrl+Shift+9` |
| 重命名 Workspace | 双击标签 |
| 重排 Workspace / Block | 拖动标签或 Block 标题栏 |

## 🚀 从源码运行

**GPUI 原生桌面**使用独立的 Rust 工作区，默认将数据写入 `~/.qterm-gpui`。它可直接连接本地终端、SSH 和 Qterm Server。旧版布局中的浏览器面板只显示可关闭的占位。

```sh
cd desktop-gpui
cargo run --locked -p qterm-desktop
```

平台依赖、隔离验证、打包和回退见 [GPUI 开发说明](desktop-gpui/README.md)。请在副本上验证旧配置，不要让旧版与候选版同时写入同一数据目录。实测平台、兼容矩阵、截图与未完成的发行验收见 [GPUI 实施记录](docs/qb-spec/evidence/QB-20261224-gpui-terminal/README.md)。

**Tauri 兼容桌面与官网**

开发环境可通过 `mise install` 准备 Node.js 24、pnpm 11.0.8、Rust 1.97.1，以及对应平台的 Tauri 2 系统依赖。

```bash
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm tauri dev` 自动使用 `Qterm Dev` / `com.qiubai.qterm.dev` 开发身份，可与已安装的正式版同时运行。`pnpm dev` 仅启动浏览器界面，不包含 Tauri IPC，无法建立真实 SSH/SFTP 连接。各平台依赖、测试和构建命令见[开发指引](docs/DEVELOPMENT.md)。

安装 GNU Make 后，也可用 `make install` 安装依赖、`make dev` 启动桌面应用、`make check` 执行前后端检查。直接运行 `make` 查看全部命令；平台要求和参数示例见[开发指引](docs/DEVELOPMENT.md#统一命令入口makefile)。

如需把当前源码作为标准应用安装到本机测试，退出 Qterm 后运行 `make install-local`（PowerShell 可用 `pnpm install:local`）。它先构建再覆盖安装，保持应用名、用户设置的版本号和现有配置。仅生成安装包可用 `make package`，或在对应系统使用 `make package-macos`、`make package-windows`、`make package-linux`。详见[本地安装与更新](docs/DEVELOPMENT.md#从本地源码安装和更新)。

## 📚 文档索引

| 文档 | 内容 |
| --- | --- |
| [开发指引](docs/DEVELOPMENT.md) | 环境准备、源码运行、测试、构建与贡献约定 |
| [安全模型](docs/security-model.md) | 凭据、主机密钥、文件传输与信任边界 |
| [故障排查](docs/troubleshooting.md) | SSH、私钥、SFTP 与开发环境常见问题 |
| [本地容器部署](docs/container-deployment.md) | host 网络、配置参数、内网 IP / HTTPS 两种案例、源码构建与备份 |
| [Server 远程 API](docs/server-runtime.md) | 单用户服务部署、HTTPS 代理、数据持久化与能力边界 |
| [发布流程](docs/release.md) | 版本检查、标签发布、CI 产物与失败处理 |
| [产品目标](docs/qb-spec/context/PRODUCT_SPEC.md) | 目标用户、核心流程与产品原则 |
| [架构规范](docs/qb-spec/context/ARCHITECTURE_SPEC.md) | 技术基线、模块边界、数据流与安全规则 |
| [架构决策](docs/qb-spec/context/DECISIONS.md) | 重要设计选择及其背景 |
| [目录地图](docs/qb-spec/DIRECTORY_MAP.md) | 仓库结构与模块职责速查 |
| [进行中的功能规格](docs/qb-spec/specs/) | 当前变更的需求、范围与验收标准 |
| [进行中的实施计划](docs/qb-spec/plans/) | 当前变更的实现步骤与验证计划 |
| [历史变更归档](docs/qb-spec/archive/) | 已完成或显式关闭的规格、计划与验证记录 |

## 🛠 技术栈

- 原生候选版使用 GPUI 和共享的 Rust 终端引擎
- 兼容桌面使用 [Tauri 2](https://tauri.app/)
- 前端：React 19、TypeScript、Vite、xterm.js、CodeMirror
- 后端：Rust、russh、russh-sftp
- 测试与质量：Vitest、Testing Library、ESLint、Clippy、rustfmt

## 🤝 参与贡献

欢迎提交 Issue、设计讨论、文档改进和 Pull Request。开始修改前请阅读[开发指引](docs/DEVELOPMENT.md)，并为认证、主机密钥、凭证持久化、Workspace、布局或文件传输等关键行为补充回归测试。

提交信息遵循 Conventional Commits，例如 `feat: add session search` 或 `fix: reject changed host keys`。界面变更请在 Pull Request 中附截图或录屏。

<a href="https://github.com/qiubai-lab/Qterm/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=qiubai-lab/Qterm" alt="贡献者">
</a>

## ⭐ Star History

如果觉得 Qterm 对你有帮助，欢迎点一个 Star 支持项目发展。

[![Star History Chart](https://api.star-history.com/svg?repos=qiubai-lab/Qterm&type=Date)](https://www.star-history.com/#qiubai-lab/Qterm&Date)

## 📜 许可证

Qterm 采用 [GNU General Public License version 3](LICENSE)，SPDX 标识为 `GPL-3.0-only`。GPLv3 允许个人使用、修改、再分发和商业使用；分发副本、二进制或衍生作品时，需遵守相应的源码提供、声明保留、修改标注和同许可证授权要求。完整条款以仓库中的许可证正文为准。
