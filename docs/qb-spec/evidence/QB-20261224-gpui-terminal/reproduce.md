# 环境、验证入口与复测步骤

[验收记录](README.md) · [性能采样](performance.md) · [兼容行为](behavior.md) · [窗口截图](gallery.md) · [开发环境](../../../DEVELOPMENT.md)

## 实测环境

- Windows 11 x64，系统版本 10.0.26100.10251，NVIDIA GeForce RTX 3080 Ti，驱动 32.0.16.1088，1920×1080。原生桌面使用 Rust 1.100.1、GPUI 0.3.0。共享服务和兼容桌面使用 Rust 1.97.1。前端及历史对照使用 Node 22.22、pnpm 11.0.8。
- Linux x86_64 使用本机 [QEMU](https://www.qemu.org/download/) 隔离运行 Debian 12，内核 6.1.0-50，OpenSSH、SFTP、Git、Bash、tmux 3.3a、Vim 9.0。测试使用回环地址和临时配置。Xvfb 与嵌套 Weston 提供 X11 和 Wayland，Mesa lavapipe 负责软件渲染。Wayland 测试启动前移除客户端的 `DISPLAY`，避免回退到 X11。无输入席位的纯无头 Weston 无法创建 GPUI 窗口，改用有虚拟键鼠的嵌套合成器后通过。
- Linux 桌面候选包使用 `cargo zigbuild` 和 Debian 动态库交叉构建，目标为 `x86_64-unknown-linux-gnu.2.35`，在虚拟机中实际解包运行。CI 按目标系统原生构建。所有运行结果均为本地观测，未触发远程工作流。
- [Docker](https://docs.docker.com/engine/install/binaries/) 29.9.3、Compose 5.8.1、BuildKit、vfs，在无外部网卡的 Linux 虚拟机中执行。首次验证把已编译的服务复制进运行阶段。随后使用原始 [Dockerfile](../../../../Dockerfile) 和完整源码从头构建成功，实际基础镜像为 `rust:1.97.1-bookworm` 与 `ubuntu:24.04`。后一次测试覆盖两个构建阶段。未向镜像仓库推送内容。

## 共享代码、服务与终端协议

在仓库根目录执行。CI 的 Python 用 3.12。本机 Python 3.10 补有 `async-timeout` 兼容层，复测建议使用 3.11 或以上。窗口与测试脚本使用 `psutil`、`asyncssh` 和 `websockets`，截图另需 Pillow。依赖版本见 [GPUI 工作流](../../../../.github/workflows/gpui.yml)。

```sh
cargo fmt --manifest-path crates/Cargo.toml --all -- --check
cargo clippy --locked --manifest-path crates/Cargo.toml --workspace --all-targets --all-features -- -D warnings
cargo test --locked --manifest-path crates/Cargo.toml --workspace --all-targets --all-features
cargo build --locked --manifest-path crates/Cargo.toml -p qterm-server
cargo test --locked --manifest-path crates/Cargo.toml -p qterm-client --test live -- --ignored --test-threads=1
python scripts/test-server-fixtures.py
python scripts/test-server-local.py
python scripts/test-server-screen-recovery.py
```

在隔离的 Linux OpenSSH 环境中再运行依赖真实服务的用例。只在一次性测试账号中使用已隔离的 sshd，避免将这些用例指向常用配置。详细前置条件见 [OpenSSH 测试](../../../../desktop-gpui/runtime/tests/openssh.rs)及[服务流水线](../../../../.github/workflows/server.yml)。

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p qterm-core --lib -- --include-ignored --test-threads=1
for name in fixtures live local retention screen-recovery takeover blocks blocks-ssh clipboard observation observation-ssh access-log
do
  python "scripts/test-server-$name.py" || exit 1
done
python scripts/test-server-clipboard.py --ssh
```

- Windows 共享工作区通过 259 项核心、16 项协议、89 项服务、3 项客户端、5 项终端单元、4 项兼容和 4 项副作用测试。依赖 OpenSSH 的核心用例由 Linux 补测。另运行 2 项原生客户端 live、14 项脚本夹具、真实 PTY 和画面进程强制重启测试。
- Linux 的 9 组共享 Rust 测试共 390 项通过，包含 OpenSSH 和显式启用的环境测试。13 组服务脚本均通过，包含真实服务端 SSH、SFTP、共享观察订阅、访问日志、凭证和主密码权限、过期接管、文件、Git 与转发。
- xterm 对照依旧需要前端测试依赖。`pnpm test:protocol` 验证 11 组 xterm 6 基线与 3 项子进程对照。测试工具不进入服务端二进制或运行镜像。

### Windows 测试目录清理

最后一次交叉验证中，剪贴板上传、回读和取消均成功，退出测试时却遇到 `server.log` 共享冲突。独立探测只向本次测试日志请求删除权限，立即关闭句柄，不修改内容。修复前 8 次有 5 次在父进程退出后仍短暂占用，约 0.4 至 15.4 ms，随后子进程全部自行退出。

[测试夹具](../../../../scripts/test-server-local.py)现在先记录当前测试服务的子进程，停止测试服务，等待子进程退出再清理临时目录。等待超时或子进程泄漏会使测试失败。另有[回归测试](../../../../scripts/test-server-fixtures.py)覆盖进程枚举失败、进程已退出、清理顺序和子进程残留。两组各 30 次真实上传均能在关闭后立即取得日志句柄，检查未发现残留进程。改动限于测试程序。

## 原生桌面

使用 [独立工具链](../../../../desktop-gpui/rust-toolchain.toml)。先在默认路径编译服务，也可设置 `QTERM_TEST_BINARY` 指向同平台的服务端可执行文件。

```sh
cd desktop-gpui
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-targets --all-features
cargo test --locked -p qterm-runtime --test accounts --test files --test git --test remote --test ssh -- --ignored --test-threads=1
cargo test --locked -p qterm-desktop --test server -- --ignored --test-threads=1
cargo build --locked -p qterm-desktop
cargo run --locked -p qterm-desktop -- --smoke
cd ..
python scripts/test-gpui-ssh.py
python scripts/test-gpui-migration.py
python scripts/package-gpui.py --check-graphs
python scripts/package-gpui.py --verify-window
```

在 Windows PowerShell 中测试当前进程的独立窗口。使用临时配置，不应同时在测试窗口手工保存文件。辅助功能工具只激活对应进程，应用在内存里检查可见文本与遮蔽，不打印密码和整棵读屏树。

```powershell
./scripts/test-gpui-accessibility.ps1
python scripts/test-gpui-picker.py
$env:QTERM_SMOKE_SCENE = "notifications"
desktop-gpui/target/debug/qterm-desktop.exe --smoke
Remove-Item Env:QTERM_SMOKE_SCENE
python scripts/test-gpui-windows.py desktop-gpui/target/candidates/Qterm-GPUI-0.7.4-windows-x64.zip
```

- [窗口脚本](../../../../scripts/test-gpui-windows.py)在临时目录启动解压程序，核对进程树、窗口恢复、旧 Web 节点与缓存、配置保留和回装。可加 `--previous` 并指定可信的上一版原生可执行文件路径，本次使用较早的 0.7.4 构建。省略该参数时只验证同包重装。不在当前用户目录执行真实安装或写入注册表。
- [迁移探针](../../../../scripts/test-gpui-migration.py)要求本地 Git 中有基线提交。由旧核心写入 v10 测试文档，新核心读取编辑，再由旧核心读取编辑结果和原始备份。另测目录锁与新版本拒写。
- [窗口对照](gallery.md)列出复拍方法。SSH 窗口使用一次性测试密钥。试验入口 `--smoke` 创建临时目录。在运行中断时可能遗留临时测试目录，请只处理本次生成的文件。

Windows 原生工作区在全特性下通过 71 项，包含 13 项文件编辑器相关测试。另外显式运行 8 项运行时集成测试和 2 项真实服务窗口测试。依赖 OpenSSH 的跳板测试在 Linux 运行。另有历史读写器测试和 100 MiB 有序日志测试分别运行，见[性能说明](performance.md)。

### Windows 全屏程序

本机系统目录中有 Microsoft Edit 1.2.1。运行[全屏测试](../../../../desktop-gpui/app/src/smoke/tui/windows.rs)，用实际 ConPTY 与 cmd 打开临时文件，输入内容后从 145×32 变为 104×23。检查保存后的文件、关闭后的主屏标记以及继续执行命令的结果。测试仅操作应用创建的临时文件。没有该程序的机器可以跳过这个单独场景。

```powershell
$env:QTERM_SMOKE_SCENE = "tui"
try {
  desktop-gpui/target/debug/qterm-desktop.exe --smoke
} finally {
  Remove-Item Env:QTERM_SMOKE_SCENE
}
```

### Windows 输入法

在支持 IMM 合成的 Windows 桌面从 `desktop-gpui/` 执行。`windows-ime-probe` 仅编译[专用测试场景](../../../../desktop-gpui/app/src/smoke/windows_ime.rs)，发行候选默认不包含这个注入入口。测试只调用本进程所建窗口的输入上下文。请让测试自行完成。

```powershell
$previousScene = $env:QTERM_SMOKE_SCENE
try {
  $env:QTERM_SMOKE_SCENE = "windows-ime"
  cargo run --locked -p qterm-desktop --features windows-ime-probe -- --smoke
} finally {
  $env:QTERM_SMOKE_SCENE = $previousScene
}
```

本次在 Windows 11 用 [ImmSetCompositionStringW](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immsetcompositionstringw) 设置合成文字，用 [ImmNotifyIME](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immnotifyime) 提交和取消。修复前，取消后系统标记的字节数已归零，窗口只收到 [WM_IME_ENDCOMPOSITION](https://learn.microsoft.com/en-us/windows/win32/intl/wm-ime-endcomposition)，应用仍显示预编辑文字并拦截按键。[窗口适配](../../../../desktop-gpui/app/src/ime/windows.rs)现在在窗口所属线程通过 [SetWindowSubclass](https://learn.microsoft.com/en-us/windows/win32/api/commctrl/nf-commctrl-setwindowsubclass) 监听结束消息。切换面板时也会取消旧组合，避免把上一个终端的文字发给新焦点。

用 2、5、10、22、40、65、72、96、130、145 字符的命令提示符各执行一轮，10 轮均通过。真实 ConPTY 显示 `qterm-ime-probe你好z`，搜索框取得“搜索”。右侧组合“旧字”时切回左侧，无需手动确认或取消，系统和应用均已清空组合。接着左侧得到“新字”。两个终端都没有收到“旧字”“搜索”或“取消”。

在八处对照 [ImmGetCandidateWindow](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immgetcandidatewindow) 与 [ImmGetCompositionWindow](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immgetcompositionwindow) 的客户区物理坐标与光标网格或输入框插入点。一次 145×32 窗口的基准记录如下。

| 初始 | 输入后 | 提交后 | 搜索 | 返回 | 右侧 | 右侧缩至 56×25 | 返回左侧 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 298,207 | 406,207 | 441,207 | 716,99 | 441,207 | 831,207 | 726,226 | 48,245 |

坐标随提示符、字号和缩放变化，测试根据当前布局计算。此结果验证 Windows 收到的定位参数与原生合成消息。仍需在交互桌面用真实拼音键盘检查实际候选窗、选词、窗口失焦恢复与跨屏移动。仅支持 TSF 或无法设置 IMM 组合的环境可能无法运行本场景。

### Windows 剪贴板

[独立测试程序](../../../../desktop-gpui/app/tests/windows_clipboard.rs)创建新的非交互[窗口站](https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations)和桌面。按[创建参数](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createwindowstationw)要求创建全新对象，使用 [GetUserObjectInformationW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getuserobjectinformationw)核对随机名称和不可见标记。创建或验证失败时直接退出。不改用当前用户的剪贴板。仅在具备相应权限的 Windows 测试机单独运行。

```powershell
cd desktop-gpui
cargo test --locked -p qterm-desktop --test windows_clipboard -- --ignored --test-threads=1
```

Windows 11 当前账号在创建窗口站时返回错误 5，没有打开系统剪贴板。随后在隔离的 Debian 虚拟机、WineHQ 11.0 和私有 Xvfb 下运行同一测试的 Windows 二进制。测试环境为 Wine 的缺失导入提供了 [ICU 77.1](https://github.com/unicode-org/icu/releases/tag/release-77-1) 的 `u_strlen_77` 导出转发，未修改二进制或交付包。通过 GPUI 与 arboard 双向文本、组合字符与 emoji、1 MiB 文本、中文文件路径、2×1 RGBA 像素保存为 PNG、清空。该结果只涵盖兼容环境。原生系统仍待验收。

### 高对比度和动画

程序启动和窗口重新激活时读取 Windows [SystemParametersInfoW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow) 中的高对比度、客户端动画偏好以及 [GetSysColor](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsyscolor) 配色。只读，不更改这些系统设置。通过 `--high-contrast` 或设置菜单单独预览。系统选色优先。窗口选择不写入远端工作区。

[颜色处理](../../../../desktop-gpui/app/src/theme/contrast.rs)按 [WCAG 相对亮度公式](https://www.w3.org/TR/WCAG22/#dfn-relative-luminance)检查可见文字的前景、背景组合。4.5∶1 是代码内阈值。测试不代表读屏软件、系统对比主题切换或整套界面无障碍认证。

### Windows 安装与回装

[MSI](../../../../desktop-gpui/packaging/windows/preview.wxs)使用 WiX 3.14.1。可在 [Windows 托管构建环境](https://github.com/actions/runner-images/blob/main/images/windows/Windows2025-Readme.md)或单独安装 WiX 的开发机打包。若工具不在 PATH，指定 `--wix-bin` 及其实际目录。

```powershell
python scripts/package-gpui.py --msi --verify-window
```

- 打包使用已验证的版本号、程序、许可证、使用说明与依赖清单。反解 MSI 检查文件字节、x64、当前用户范围、独立升级系列和目录。WiX 只例外处理 ICE61 与 ICE91 两项检查。其一因内部候选版允许相同版本号更新，其二因本产品明确拒绝全机安装。其余安装数据库检查保持开启。
- 在隔离的 Debian 12 虚拟机以 Wine 8.0 的 64 位临时前缀调用真实 `msiexec`。上一包为测试夹具，其中 MSI 版本设为 0.7.3，程序为较早的 0.7.4 原生构建。将新包与同名 ZIP 放在一起。运行 `python scripts/test-gpui-msi.py current.msi --previous earlier.msi --wine /usr/lib/wine/wine64` 时需将示例名替换为实际文件名，保留归档名。测试覆盖新装、升级后的四个文件与快捷方式、拒绝直接降级、完整卸载、老包回装、配置与额外文件保留。64 位 Wine 初始化有缺少 32 位组件的警告。未在 Wine 中验证应用窗口。
- 原生 Windows 安装测试接入手动工作流的临时运行器。`--native` 会为当前用户实际安装并卸载，只用于空白测试环境。没有在本机真实用户下执行。Windows 实际窗口和配置验证运行的是 ZIP 中逐字节匹配的程序。

### Linux 运行检查

使用实际登录的桌面环境，或在安装了 Vulkan 驱动、Xvfb、D-Bus、tmux、Vim 与字体的 Linux 机器上启动隔离实例。测试 Git 操作前需要安装 Git。依赖清单和 OpenSSH 的设置见[工作流](../../../../.github/workflows/gpui.yml)。在仓库根目录执行以下命令。系统剪贴板用例还需 `xclip`、`xdotool`、`xauth` 和 `dbus-monitor`。输入法用例加装 `fcitx5`、`fcitx5-modules` 和 [fcitx5-pinyin](https://packages.ubuntu.com/noble/fcitx5-pinyin)。

```sh
cd desktop-gpui
cargo test --locked -p qterm-runtime --test openssh -- --ignored --test-threads=1
xvfb-run -a dbus-run-session -- cargo test --locked -p qterm-desktop --test server -- --ignored --test-threads=1
cargo build --release --locked -p qterm-desktop
python ../scripts/test-gpui-x11.py --exe target/release/qterm-desktop
python ../scripts/test-gpui-x11.py --pinyin --exe target/release/qterm-desktop
GPUI_X11_SCALE_FACTOR=1.5 python ../scripts/test-gpui-x11.py --pinyin --exe target/release/qterm-desktop
for scene in split tui narrow closing git resize drag notifications editor conflict code
do
  LC_ALL=C.UTF-8 QTERM_SMOKE_SCENE="$scene" xvfb-run -a dbus-run-session -- target/release/qterm-desktop --smoke || exit 1
done
GPUI_X11_SCALE_FACTOR=1.5 QTERM_SMOKE_SCENE=hidpi xvfb-run -a -s "-screen 0 3840x2160x24" dbus-run-session -- target/release/qterm-desktop --smoke
cd ..
```

Linux 本地执行 7 组原生集成测试共 16 项。解压候选包后用归档内的二进制重复上述 12 个 X11 场景，均返回 0。清空显示环境后进程返回 1，未出现静默挂起。已有带输入席位的 Wayland 会话时，在会话中执行以下命令。本次通过 5 项。

```sh
for scene in split drag closing git notifications
do
  env -u DISPLAY XDG_SESSION_TYPE=wayland QTERM_SMOKE_SCENE="$scene" desktop-gpui/target/release/qterm-desktop --smoke || exit 1
done
```

[剪贴板与通知测试](../../../../scripts/test-gpui-x11.py)在私有 Xvfb 和 D-Bus 上运行普通候选程序。用真实 PTY 执行只读写测试字节的脚本。验证独立 xclip 进程收发、查询无应答、1 MiB 和超限、多行取消与确认、嵌入终止符防护、失焦通知隐藏正文、通知服务缺失后重新输入。无需访问当前用户的显示器或系统剪贴板。该测试验证发出的通知请求，未观察通知中心是否弹出。

### Linux 应用菜单和系统文件选择器

需要 `desktop-file-utils`、`libglib2.0-bin`、`xdg-desktop-portal` 和 `xdg-desktop-portal-gtk`。在 Linux 环境中从仓库根目录执行。

```sh
python scripts/test-gpui-picker.py --exe desktop-gpui/target/release/qterm-desktop
python scripts/package-gpui.py
python scripts/test-gpui-linux.py desktop-gpui/target/candidates/Qterm-GPUI-*-linux-x64.tar.gz
```

[应用菜单检查](../../../../scripts/test-gpui-linux.py)仅写入临时 HOME。检查 512×512 图标、启动器和权限，通过 `gio launch` 调用 `.desktop`，观察窗口 WM_CLASS 和 Shell 进程。发送正常关闭请求，核对窗口位置文件。可用 `--previous 旧包路径` 指定前一包，默认使用同一包验证重装。本次使用两次独立构建的 0.7.4 原生归档，首次启动调整大小，升级、卸载再回装均保留 948×585 窗口，用户文件未变。没有覆盖发行版包管理器或历史 Tauri 包升级。

[文件选择器检查](../../../../scripts/test-gpui-picker.py)在私有 X 服务器和 D-Bus 会话中启动 GTK 保存窗口，按 Escape 返回密码表单。另用不可达的会话总线模拟门户缺失，检查表单错误提示。两种情况均验证两次密码输入得到保留，Escape 后焦点恢复，再次进入时字段为空，未创建凭证库。

### 拼音与候选窗

使用普通二进制、私有 Fcitx5 及 XIM 驱动真实键盘事件。输入 `nihao` 期间 PTY 不收到拼音，选择后只收到一次“你好”。再开始组合、按 Escape、切到搜索框输入中文、切回英文键盘，终端只再收到一个 `z`。比较的是独立候选窗口的实际屏幕坐标。最初两次都停在 (82, 672)，修复后触发 GPUI 坐标刷新。两种缩放各连续通过三轮。

| 虚拟显示器 | 第 4 行第 4 列 | 第 13 行第 28 列 | 搜索框 |
| --- | --- | --- | --- |
| 1280×800，100% | (126, 210) | (314, 381) | (799, 157) |
| 3840×2160，150% | (1147, 789) | (1429, 1045) | (2157, 709) |

另外测试两个独立的真实 PTY。修复前在左侧输入 `nihao`，点击右侧再选词，右侧错误地收到“你好”。测试中的 Fcitx5 在服务内部组合，应用没有收到预编辑文字。只清空本地组合缓冲无法隔离这个输入。

修复后应用使用 [XIM 上下文适配](../../../../desktop-gpui/vendor/zed-xim/README.md)在输入目标变化时请求重置，忽略旧上下文尚未完成的回包。测试先确认旧候选窗自动消失，两个终端均未收到旧文字，拼音模式仍有效。再在右侧输入 `ni`、选词、切换英文并输入 `b`。重复切换时取消右侧拼音后输入英文。左侧最终只有 `你好za`，右侧只有 `你bb`。两个缩放各通过三轮。另有 [5 个协议单测](../../../../desktop-gpui/xim/src/tests.rs)覆盖握手时序、迟到回包、同步应答、连续切换和旧上下文的释放。

在仓库根目录运行以下压力测试。脚本只在临时 Xvfb、D-Bus 和 Fcitx5 环境中记录模拟输入。需要能够输出 XIM 协议名称的 Fcitx5。普通 `--pinyin` 不依赖日志内容。

```sh
python scripts/test-gpui-x11.py --exe desktop-gpui/target/release/qterm-desktop --xim-stress 65
```

一次冷启动中观察到 Fcitx5 无法获得输入焦点。调试时打开 `xim=5` 日志、缩短首帧到探测焦点之间的间隔，逐次重建窗口、显示器和输入法。在这个专门放大时序差异的环境里，修复前 65 次中 60 次在 `XIM_OPEN` 前就设置了光标，另 3 次先发送了上下文重置，只有 2 次成功。该比例不能用于估算日常失败率。修复后相同条件下 65 次全部握手成功。两轮各 20 次窗口重新激活的测试中，修复前每轮产生 21 个上下文且均未主动释放。修复后每轮创建 21 个，释放 20 个，最后一个随应用退出断开。

归档后再用上面的脚本检查一次，65 次启动、20 次重新激活及其后的拼音选词均通过。同时在 100% 和 150% 显示比例各跑 3 轮完整双面板流程。所有窗口使用合成文本，原始按键和协议日志随临时目录移除。

两个独立显示配置不覆盖正在组合时拖到另一台显示器的行为。候选框相对运动是测试断言，数值随显示器、字体与词库变化。

### macOS 覆盖范围

实际构建与验收需在 [macOS 两个独立任务](../../../../.github/workflows/gpui.yml)或各自目标机完成。使用 Xcode 及 Metal 工具，在原生桌面会话运行 `python scripts/package-gpui.py --verify-window`。继续检查包内架构、签名身份、权限、输入法和多屏恢复。默认的本地签名不满足正式分发要求。

两个任务使用 [GitHub 托管的 x86_64 和 arm64 运行器](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)。打包时对解压出来的应用执行[临时目录内的安装、更新、回退与卸载检查](../../../../scripts/gpui_macos_installer.py)，默认使用当前包模拟重装。手动运行流水线时打开 `desktop_smoke` 可在支持图形显示的运行器上验证真实窗口。此选项也会在 Windows 运行私有剪贴板、选择器和可选的 Edit 测试。需要原生 Windows 测试账号有创建非交互窗口站的权限。macOS 目标机使用两份不同的可信候选包时可直接运行下列命令。

```sh
python scripts/gpui_macos_installer.py "/path/new/Qterm GPUI.app" --previous "/path/old/Qterm GPUI.app" --verify-window
```

本机已运行 3 个[跨平台文件操作测试](../../../../scripts/test-gpui-macos.py)，重复 50 次。覆盖成功更新、失败自动回退、错误标识和缺文件拒绝。尚未在 macOS 运行签名检查或启动应用。

本机以 Zig 交叉构建了未修改的 `qterm-runtime` 和 `qterm-clipboard` 的 ARM64 与 x86_64 库。另在与本仓库隔离的副本里，让上游 `gpui_platform_apple 0.3.0` 的构建脚本可以在 Windows 主机执行并加载配套源码，启用 `gpui_platform/runtime_shaders`，对两个 Apple 目标完成 `qterm-desktop --all-targets` 类型检查。此临时适配未写入仓库或 Cargo 锁文件。该检查没有链接或运行 macOS 应用，也没有验证正式 Metal 产物、签名和公证。

## 纯 API 镜像

在装有 Docker 和 Compose 的 Linux 主机运行。测试会在隔离的临时目录和端口创建容器，不要指向业务实例。

```sh
docker build -t qterm-server:local .
python scripts/test-server-container-entrypoint.py
for name in local retention screen-recovery takeover blocks clipboard
do
  python "scripts/test-server-$name.py" --container || exit 1
done
python scripts/test-server-compose.py
```

完整构建在虚拟机内通过回环代理读取带签名索引的 Ubuntu 缓存，使用 BuildKit 的 `cargo_config` 挂载提供由锁文件校验的 494 个 crate。本地离线源只在构建阶段可见。镜像检查验证最终层没有 Node、npm、Cargo、rustc 或源码目录。检查入口、6 组容器用例及 Compose 均通过。Compose 还验证未认证访问、登录、资源路径 404、会话及重新创建后的持久化。

## 过渡桌面和历史互通

Windows 上保留 `f4a755e` 的 Git 对象，先安装当前兼容桌面的前端依赖并编译服务端。历史夹具使用独立临时源码树和测试账号。历史探针需要构建期下载步骤，不能用它们作为正常桌面发行入口。

```powershell
pnpm install --frozen-lockfile
pnpm check
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features
python scripts/build-legacy-benchmark.py
python scripts/test-legacy-remote.py --exe desktop-gpui/target/legacy/qterm-legacy-bench.exe
python scripts/test-gpui-legacy-server.py --tauri desktop-gpui/target/legacy/qterm-legacy-bench.exe
```

前端检查通过 ESLint、TypeScript、Vite、1,611 项 Vitest 和 60 项 Node 测试，分别跳过 2 项、1 项。兼容桌面 Rust 测试通过 74 项。实测还构建过 MSI 与 NSIS 作为兼容性检查。历史 S1 与当前 S2 的结果见[矩阵](README.md#远程兼容组合)。

## 签名与依赖检查

[签名回归](../../../gpui-signing.md)使用 `python scripts/test-gpui-signing.py`。普通测试不接入系统证书或公证服务。指定 `QTERM_TEST_GPG=1` 后，真实签名测试会在临时目录生成一次性密钥，对测试归档签名并检查错误指纹与内容变化。在 Windows 11 和无外网的 Debian 12 上，含此项的 8 项测试均通过。

离线 `cargo audit` 使用本地 RustSec 快照 `bc59f0e`。三个锁文件检查返回 0，仍报告共享工作区 11 条、原生工作区 15 条、兼容桌面 24 条允许告警，涉及停止维护、健全性和已撤回的版本。发布前应以最新通告重新评估每个目标的实际依赖链。离线检查不覆盖运行环境或更新后的通告。
