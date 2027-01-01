# Qterm 开发指引

## 选择工作区

| 目标 | 目录和工具链 | 本地入口 |
| --- | --- | --- |
| GPUI 原生桌面 | `desktop-gpui/`，Rust 1.100.1 | `make dev` 或 `mise run dev` |
| API 与共享 Rust 库 | `crates/`，Rust 1.97.1 | `mise run dev-server` 或 `make dev-server` |
| 官网与模拟演示 | `site/`、`src/`，Node.js 22 或 24，pnpm 11.0.8 | `pnpm dev` 或 `pnpm dev:demo` |

根目录的 Makefile 需要 POSIX shell。下文中的 Make 和 Python 命令均从仓库根目录运行。直接执行 Cargo 时请先进入对应工作区，包括 Windows PowerShell，以便 rustup 按各自的 `rust-toolchain.toml` 选择版本。若外部环境设置了 `RUSTUP_TOOLCHAIN`，先用 `rustup show active-toolchain` 和 `rustc -V` 核对版本。

## 桌面开发

桌面使用 Rust 和 GPUI，构建与运行无需 Node.js。`app/src/` 负责窗口、布局、面板和输入，`runtime/src/` 负责会话、传输、账户和配置。`clipboard/` 和 `xim/` 提供平台适配。桌面图标与字体位于 `desktop-gpui/app/assets/`。

- macOS 上安装 Xcode 和 Metal 编译工具，可用 `xcrun -sdk macosx metal --version` 检查。
- Windows 上安装 MSVC C++ 桌面开发工具和 Windows SDK。生成 MSI 另需 WiX 3。
- Linux 上需要 C/C++ 构建工具、pkg-config、图形与字体相关开发库。运行窗口需要可用的 X11 或 Wayland 会话、GPU 驱动与系统字体。详见[桌面运行说明](../desktop-gpui/README.md)。

在仓库根目录运行 `make dev` 或 `mise run dev` 启动 Qterm Dev。`make dev-gpui` 和 `mise run dev-gpui` 仍可用。`make build` 编译开发版，`make package`（或 `make package-gpui`）打包发布版。直接用 Cargo 时请先切到桌面工作区。

```sh
cd desktop-gpui
cargo run --locked -p qterm-desktop
cargo run --locked -p qterm-desktop -- --smoke
cargo test --locked -p qterm-desktop --bin qterm-desktop
```

### 从源码安装和更新

macOS 和 Windows x64 使用同一个 mise 任务。准备好上面的 Rust 和平台工具，保存会话并退出安装版，然后从仓库根目录运行以下命令。第一行只检查环境和安装目标，第二行从当前源码构建、校验并安装 Release 版。更新时重复执行相同命令。

```sh
mise run install-local -- --dry-run
mise run install-local
```

需要在安装前运行窗口测试时，用 `mise run install-local -- --verify-window`。测试使用临时配置。安装器只使用本次构建的产物，保留原有用户配置。原来的 `make install-local` 仍可用，支持 `ARGS=--dry-run` 和 `PYTHON` 覆盖。

#### Windows x64

需要 `python`（3.10 以上）和 WiX 3。直接运行 `mise run install-local`，脚本会依次检查 `WIX`、`PATH`、Program Files 下的 `WiX Toolset v3.*\bin` 和 `%LOCALAPPDATA%\tauri\WixTools3*` 缓存。在同一安装目录或缓存下优先使用较新的完整版本。可用 `mise run install-local -- --dry-run` 查看选中的路径。

如果工具位于其他目录，或要固定版本，可在 PowerShell 或 Git Bash 中用 `--wix-bin` 指定路径。指定的目录必须同时包含 `candle.exe`、`light.exe`、`dark.exe` 和 `WixUIExtension.dll`，缺少文件时会停止安装。

```sh
mise run install-local -- --wix-bin "C:/Program Files (x86)/WiX Toolset v3.14/bin"
```

此命令通过 MSI 为当前用户静默安装或更新 `%LOCALAPPDATA%\Qterm GPUI Preview`，可从开始菜单打开 **Qterm GPUI Preview**。它会更新已有的发布版 MSI，允许相同版本号的源码构建覆盖安装。请勿将便携版解压到此目录。安装失败时按提示查看日志。若要降级，先在「已安装的应用」中卸载新版，再安装旧版。

#### 在 macOS 上从源码安装

任务调用 `python3`，支持 Xcode 自带的 Python 3.9。默认使用本地临时签名，安装到 `/Applications/Qterm GPUI.app`，无需开发者证书。没有系统目录写权限时，可用 `mise run install-local -- --applications-dir ~/Applications` 安装到用户目录。

安装器只替换标识为 `dev.qterm.gpui` 的同名应用，不会关闭进程或改动 `Qterm.app`、`Qterm Dev` 及其配置。替换或校验失败时自动恢复上一个 GPUI 应用。如果恢复也失败，安装器会保留同目录下的 `Qterm GPUI.app.previous` 并提示路径。

### 开发版与安装版并行使用

| 构建 | 应用标识 | 默认配置目录 | 自定义路径记录 |
| --- | --- | --- | --- |
| Qterm Dev（`cargo run`） | `dev.qterm.gpui.dev` | `~/.qterm-gpui-dev` | `~/.qterm-location.gpui.dev.json` |
| GPUI 预览安装包、`cargo run --release` | `dev.qterm.gpui` | `~/.qterm-gpui` | `~/.qterm-location.gpui.json` |

开发版窗口带有 `DEV` 标记。用 `make dev ARGS=--version` 或 `mise run dev -- --version` 可核对版本。macOS 启动时会在可执行文件旁生成 `Qterm Dev.app`，默认位于 `desktop-gpui/target/debug/`，不会安装到应用程序目录。Windows 和 X11 使用带 `DEV` 标记的图标，Wayland 的图标显示取决于桌面环境。

首次启动开发版不会复制或迁移原有数据。此前通过开发命令保存的配置仍在原目录。两版分别保存本机连接、凭证库、工作区、偏好和缓存。连接同一台 Qterm Server 时，远端数据仍由服务器管理。

用 `make dev ARGS=--smoke` 或 `mise run dev -- --smoke` 打开临时窗口自测。`--smoke` 始终使用临时目录，优先于 `--config-dir`。手动测试时可用 `--config-dir <绝对路径>` 指定独立副本，仅对本次运行生效。避免手动将两版指向同一目录。升级和回退见[桌面指南](../desktop-gpui/README.md)。

### 专项验证

- 从根目录执行 `python3 scripts/test-gpui-migration.py`，验证旧配置读取、布局修改和备份往返。需要本地 Git 能读取基线提交 `f4a755e56b7e50e8dbf1757a61d1514a2dc513d5`。脚本从历史归档构建读取器，无需安装旧客户端。
- 在图形桌面设置 `QTERM_SMOKE_SCENE=image` 后运行窗口自测，可验证内置图片。设为 `parity` 可检查快捷键、关闭保护和工具面板。Windows 的 `resize` 场景见 [ConPTY 回归](conpty-resize-testing.md)。测试后清除环境变量。
- 在 Linux 上用 `python3 scripts/test-gpui-x11.py` 启动隔离的 Xvfb 和 D-Bus。加 `--pinyin` 使用临时 Fcitx5 验证预编辑、候选位置、确认和取消。`--xim-stress 65` 检查快速启动和窗口切换。参见 [X11 输入法适配](../desktop-gpui/vendor/zed-xim/README.md)。
- 在 Linux 或 Windows 上用 `python3 scripts/test-gpui-picker.py` 检查保存框。远程会话、OpenSSH 和其他需要环境的测试见[桌面工作流](../.github/workflows/build-desktop.yml)及[桌面指南](../desktop-gpui/README.md)。

### 远程会话集成测试

在临时环境安装 `asyncssh==2.25.0`，确保 `python` 指向该环境，或设置 `PYTHON` 指定解释器。以下测试在回环地址启动临时服务。若只验证 HTTP 和文件、Git、会话恢复，可省去 `--test ssh` 和 Python 依赖。

```sh
cd crates
cargo build --locked -p qterm-server
cargo test --locked -p qterm-client --test live -- --ignored --test-threads=1
cd ../desktop-gpui
cargo test --locked -p qterm-runtime --test terminal_palette -- --include-ignored
cargo test --locked -p qterm-runtime --test accounts --test files --test git --test remote --test ssh -- --ignored --test-threads=1
```

`terminal_palette` 使用 Rust 回环 SSH 服务验证首次颜色查询、切换主题和重连后的颜色覆盖。Unix 上还会通过本机和服务端的真实 PTY 读取回复。只运行这组测试无需安装 Python 依赖。可在图形桌面运行 `QTERM_SMOKE_SCENE=layout_stability cargo run --locked -p qterm-desktop -- --smoke`，检查切换三种主题后的终端画面。

在 Unix 上验证旧服务端时，从 `desktop-gpui/` 运行 `QTERM_TEST_BINARY=/path/to/v1.0.3/qterm-server cargo test --locked -p qterm-runtime --test terminal_palette server_host_pty_reports_the_viewers_palette -- --ignored`。测试将临时配色命令发送到测试专用的 Shell，并读取实际的 OSC 回复。

在图形桌面上，从 `desktop-gpui/` 运行 `cargo test --locked -p qterm-desktop --test server real_window -- --ignored --nocapture`。测试会在远程工作区锁定时调整窗口，解锁后检查原会话的内容、终端画面和服务端行列数是否与当前分屏一致。它还会在断开后从临时目录重新读取远程标签，点击侧栏中非默认的工作区，检查解锁后的目标和取消登录后的记录。

需要验证历史服务的画面格式时，安装站点依赖后，在根目录运行 `python3 scripts/test-gpui-legacy-server.py`。它从 Git 基线提取服务，在临时目录校验并构建旧版 xterm 画面进程。该检查需要访问 npm 仓库。

## API 与共享 Rust 库

`qterm-core` 的业务规则放在 `domain/`，用例放在 `application/`，接口放在 `ports/`，SSH 与持久化实现放在 `infrastructure/`。`qterm-protocol` 提供共享数据类型，`qterm-terminal` 提供终端引擎，`qterm-client` 直连 API，`qterm-server` 提供 HTTP 和 WebSocket 服务。

在仓库根目录运行 `mise run dev-server`（需要 Python 3）。首次启动时，若未配置密码文件，按提示输入并确认服务登录密码（12–1024 个 UTF-8 字节）。脚本调用服务端的 `hash-password`，只将 Argon2id 哈希保存到 `.server-secrets/password`，下次启动自动复用。数据默认保存在 `.server-data/`。这两个目录均已被 Git 忽略。

在线改密后，`.server-data/auth/login-password.json` 的自定义哈希优先生效。忘记连接密码时，先停止开发服务。在 `crates/` 内运行 `cargo run --locked -p qterm-server -- reset-password`，将 `QTERM_DATA_DIR` 设为原开发数据目录的绝对路径。若追加 `--use-initial`，还要按启动配置指定 `QTERM_PASSWORD_FILE` 或 `QTERM_PASSWORD_HASH_FILE`。详见[修改与重置连接密码](server-runtime.md#修改与重置连接密码)。

在另一终端运行 `mise run dev`，从「服务环境」连接 `http://127.0.0.1:8080`。可访问 `/healthz` 检查状态。服务只提供 API，根路径返回 404。保存工作后按 Ctrl+C 停止服务。

自定义监听地址时同时设置 `QTERM_LISTEN` 和 `QTERM_PUBLIC_ORIGIN`，用 `QTERM_DATA_DIR` 指定数据目录。非交互式启动请提前准备默认密码文件，或设置 `QTERM_PASSWORD_FILE` 和 `QTERM_PASSWORD_HASH_FILE` 其中之一。相对路径从仓库根目录解析。原有 `make dev-server` 仍会读取已准备好的密码文件。详见[服务配置](server-runtime.md#本地开发与检查)。

## 站点与浏览器演示

```sh
pnpm install --frozen-lockfile
pnpm dev
pnpm dev:demo
```

两个开发命令共用端口 1422，任选其一。`pnpm dev:demo` 自动打开演示。站点源码和静态资源在 `site/`，样式在 `src/site/`，模拟工作台入口为 `src/demo/main.tsx`。前端只用浏览器 API 与内存服务。详见[演示范围和验收](browser-demo.md)。

## 质量检查与打包

| 根目录命令 | 覆盖范围 |
| --- | --- |
| `make check` | 依次检查桌面、共享 Rust 和站点，需要前端依赖 |
| `make check-gpui`、`make check-server` | 各自工作区的 rustfmt、Clippy 与全目标全特性测试 |
| `make check-rust` | 两个 Rust 工作区，无需前端依赖 |
| `pnpm check` | 源文件行数、ESLint、Vitest、脚本测试、类型、站点构建与产物校验 |
| `pnpm test:demo` | 演示服务与引导的快速回归 |
| `pnpm test:protocol` | 使用 xterm 对照终端样例，构建并验证服务端画面进程 |
| `make audit-rust` | 用 cargo-audit 检查两个 Rust 锁文件 |
| `mise run install-local` | 在 macOS 和 Windows x64 上构建并安装或更新 Qterm GPUI |
| `make package ARGS=--verify-window` | 构建、解包并验证原生桌面，需要图形会话，macOS 支持 Python 3.9+，其他平台使用 3.10+ |
| `make package-server` | 生成独立的 API 测试包 |

用 `make help` 查看全部入口。打包不会自动发布。当前平台矩阵、分支验证、标签发布与签名见[发布流程](release.md)。

运行 `python scripts/test-gpui-install-local.py` 和 `python scripts/test-gpui-macos.py` 可在临时目录测试安装、升级和失败处理（macOS 可用 `python3`）。仅在全新的 Windows 测试账户中运行 `python scripts/test-gpui-msi.py <MSI 路径> --native`，它会实际安装和卸载预览版，需要同目录下的配套 ZIP。

Rust 单测放在模块旁，集成测试放在各 crate 的 `tests/`。前端测试使用同目录的 `*.test.ts` 或 `*.test.tsx`。回归测试优先覆盖认证、主机信任、持久化、布局、传输及失败处理。源文件行数检查对存量大文件记录上限，缩小时收紧基线，新增逻辑按职责拆分。

提交使用 Conventional Commits。PR 说明行为变化、迁移影响与实际验证结果，界面调整附截图或录屏。提交对应依赖锁文件。
