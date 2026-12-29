# Qterm GPUI 预览版

这是独立的原生桌面客户端。应用使用 GPUI 绘制界面，可直接打开本机 Shell、连接 SSH，或通过 HTTP 与 WebSocket 使用 Qterm Server。桌面运行不需要 Node、前端资源、WebView 或本机 HTTP 代理。服务不提供网页。官网的演示数据与实际服务器无关。

## 启动

[发布页](https://github.com/qiubai-lab/Qterm/releases)提供以 `Qterm-GPUI-` 开头的 macOS Apple Silicon ZIP、Windows x64 ZIP 和 MSI。Intel Mac 和 Linux 需自行构建。先对照包外的 `.sha256` 校验下载内容。默认构建的 Windows 程序和安装包未签名，macOS 使用本地临时签名，未经公证。对于单独签名的候选包，还应核对发布者身份。请只运行来源可信的包。

| 平台 | 操作 |
| --- | --- |
| Windows x64 | ZIP 解压到独立目录后运行 `qterm-desktop.exe`。也可使用 MSI 为当前用户安装，从开始菜单打开 **Qterm GPUI Preview**。程序位于 `%LOCALAPPDATA%\Qterm GPUI Preview`。需要 ConPTY、Direct3D 和系统字体。 |
| macOS Apple Silicon | 解压 ZIP。将 `Qterm GPUI.app` 复制到用户的应用程序目录，保留旧版 `Qterm.app`。系统策略拒绝启动时，先核对下载来源、校验值和签名。 |
| Linux x64（自行构建） | 在 X11 或 Wayland 桌面中解包，运行 `./qterm-desktop`。需要可用的 GPU 驱动、系统字体和 xkbcommon。连接服务时需要系统 CA 证书包（Debian 上为 `ca-certificates`）。建议安装 Noto CJK。可将程序放进 PATH，将 `dev.qterm.gpui.desktop` 放入 `~/.local/share/applications/`，将同名 PNG 放入 `~/.local/share/icons/hicolor/512x512/apps/`。 |

高对比度可以从「设置」菜单临时开启，也可带 `--high-contrast` 启动。此选项仅改变当前窗口的显示，不会覆盖原有主题或服务器设置。Windows 还会在启动和重新激活窗口时读取系统高对比度与动画偏好。系统开启高对比度后优先使用系统配色。

窗口无法创建时从终端检查错误信息。Windows 图形版会显示启动错误。可以用 `--version` 查看版本，用 `--smoke` 在临时目录运行窗口自测。自测会创建真实本机 Shell、派发测试按键并自动退出。不要在自测中输入自己的数据。

在本目录执行 `QTERM_SMOKE_SCENE=parity cargo run --locked -p qterm-desktop -- --smoke` 可检查真实本机终端的关闭保护、取消后会话保留、连接搜索、标签重命名、快捷键和工具面板。该场景需要图形桌面。

在图形桌面执行 `QTERM_SMOKE_SCENE=panel-ime cargo run --locked -p qterm-desktop -- --smoke` 可检查 Git 提交框、文件路径、文件名筛选、正文编辑和文内搜索。测试使用临时仓库，通过 GPUI 输入接口模拟拼音预编辑和中文上屏，核对每次输入和工作台重绘后的光标与候选窗定位。

在图形桌面执行 `QTERM_SMOKE_SCENE=scrollbar cargo run --locked -p qterm-desktop -- --smoke` 可检查终端回滚、文件列表和编辑器的滚动条。测试使用临时目录，覆盖边缘悬停、点击轨道、跨区域拖动和松手。

在图形桌面执行 `QTERM_SMOKE_SCENE=links cargo run --locked -p qterm-desktop -- --smoke` 可检查链接悬停、跨行网址、拖选、取消和确认。测试在临时目录记录浏览器请求，不访问网址或系统剪贴板。

## 第一次使用

1. 顶部每个标签对应一个工作区，最多十个。拖动面板标题移动面板，双击分隔条恢复等分。终端标题栏可选择连接、查找、分屏、打开菜单和关闭。
2. 用右栏「连接」添加 SSH 配置，选择认证方式和跳板。逐跳核对主机指纹。已知指纹变化会阻止连接，先通过独立渠道确认主机变更。
3. 「凭证」管理当前环境的密码、密钥和主密码。初始化时单独保存恢复文件。锁定凭证库与遮蔽整个工作区是两个操作，遮蔽需先初始化主密码。
4. 在终端所在目录打开「文件」或「Git」。点击路径可直接输入目录，按列头排序，按住 Shift 连选或使用 Ctrl / ⌘ 多选。Markdown 支持标题、列表、表格和代码块预览，超出预览限制时显示源码。文本编辑器支持 UTF-8、查找与版本冲突处理，文件上限 2 MiB。图片预览显示 PNG、JPEG、WebP、GIF 的静态画面，原文件上限 25 MiB，尺寸和解码内存另有限制。
5. 在「网络」里选择 SSH 目标并手动启动转发。恢复布局不会自动启动监听。
6. 单击终端中的 OSC 8 链接或普通 HTTP(S) 网址，核对弹窗中的「实际访问地址」，再选择「外部浏览器打开」。地址最多显示三行，悬停在地址框上可查看完整链接，内容过长时可用滚轮查看。地址可选中或整段复制，按 Esc 取消。拖动可选取终端文字。程序接管鼠标时，按住 Ctrl 或 ⌘ 单击链接。

| 操作 | Windows / Linux | macOS |
| --- | --- | --- |
| 新建工作区 | Ctrl+Shift+T | ⌘T |
| 左右分屏 | Ctrl+Shift+D | ⌘D |
| 上下分屏 | Ctrl+Shift+Alt+D | ⌘⌥D |
| 关闭面板 | Ctrl+W | ⌘W 或 Ctrl+W |
| 按编号切换工作区 | Ctrl+Shift+1…9 | ⌘1…9 |
| 查找、粘贴 | Ctrl+Shift+F、Ctrl+V | ⌘F、⌘V |
| 复制选区 | Ctrl+C | ⌘C |
| 编辑器保存 | Ctrl+S | ⌘S |
| 编辑器缩进选中行、取消缩进 | Tab、Shift+Tab | Tab、Shift+Tab |
| 按词移动 | Ctrl+← / → | ⌥← / → |
| 按词删除 | Ctrl+Backspace / Delete | ⌥Backspace / Delete |
| 撤销、重做 | Ctrl+Z、Ctrl+Shift+Z | ⌘Z、⌘⇧Z |
| 终端菜单 | Shift+F10 | Shift+F10 |

双击标签可就地重命名，回车保存，Esc 取消。标签过多时可滚动或用两侧箭头查看。点击面板标题中的连接名可搜索主机、用户名和连接名称，使用方向键展开分组，按回车选中。

拖动面板标题可调整布局。移到另一面板的中心时交换位置，移到边缘时按预览区域拆分。工作区标签菜单支持重命名、关闭其他工作区或关闭一侧的工作区。批量关闭前会请求确认。

窗口置顶支持 macOS、Windows 和 X11。Wayland 下请使用桌面环境的窗口菜单。

「系统设置 → 外观」和「字体」保存到本机当前配置目录。主题和终端、文件管理、Git 的字号保存在 `device/appearance.json`，字体预设保存在 `device/font-preset-gpui.json`，切换动画保存在 `device/workspace-switch-gpui.json`。在任意环境修改后，本机所有环境共用。连接或重新登录服务器不会覆盖本机外观，其他设备也不受影响。

切换主题时，本机终端、直连 SSH 和远程工作区会更新终端调色板。应用可用 OSC 4 查询 256 色，用 OSC 10、11、12 查询前景色、背景色和光标色。应用自己设置的颜色会保留到它重置颜色或终端重置为止。只在启动时读取配色的应用需要重新启动才能使用新颜色。

远程工作区由 Qterm Server 回答颜色查询。旧服务端仍可连接，完整的调色板同步需要同时升级桌面端和服务端。直连 SSH 无需在远端安装 Qterm Server。

连接不支持自动同步的旧服务端时，打开「服务环境 → 复制临时配色命令（Shell）」。退出前台应用，在目标终端的 Bash 或 Zsh 提示符下粘贴并执行，再启动应用。该命令只设置当前会话的调色板，不修改 Shell 配置。换主题或新建会话后需重新复制并执行。

「系统设置 → 安全」中的锁定策略，以及「高级」中的 OSC 7 目录跟踪和禁用 Bash 历史记录，按当前环境分别保存。

「系统设置 → 高级 → 终端通知」分别控制未读与系统通知、系统通知正文。设置对本设备上的所有环境生效。新配置默认隐藏正文，显示正文可能在系统锁屏上暴露终端内容。

没有选区时 Ctrl+C 交给终端。Esc 先退出当前对话框、查找或粘贴操作。终端输入会在正在准备的粘贴之后按顺序发送。

将文件或图片粘贴、拖入终端时，无需再次确认。本机终端直接插入路径，SSH 和服务器终端会立即上传，暂存成功后插入远端路径。多行、超长或带转义字符的文本仍需确认。

终端右下角的气泡显示文件名、已传大小、总大小、进度和平均速度。多文件按整批统计。上传时按 Esc 或点击 × 可取消。路径插入后，气泡原地显示「已粘贴」，保留满格进度条和传输数据，2.4 秒后淡出。点击 × 可提前关闭提示。

## 远程服务

在「服务环境 → 连接服务器…」中输入与 `QTERM_PUBLIC_ORIGIN` 一致的协议、主机和端口，不附加 API 路径。选择「连接」保存来源，然后在登录框输入服务登录密码。例如 `https://terminal.example.com`。公网使用 HTTPS。登录密码与凭证库主密码分别验证。服务已有使用者时，明确接管将撤销原客户端访问权。

如果服务器已设置主密码，可在登录时开启「信任此设备 24 小时」，默认关闭。断开后再连接同一地址只需输入主密码。HTTP 和 HTTPS 均支持，HTTP 会明文传输密码和会话数据，仅限可信网络。设备密钥保存在系统凭据存储中。若系统凭据存储不可用，仍可手动登录。要提前取消信任，请选择「服务环境 → 退出登录并取消设备信任」。更多失效条件见[安全模型](../docs/security-model.md#凭据边界)。

每台服务器有自己的工作区、文件系统、主机信任和凭证库。「本地」在服务器环境下指服务主机或容器。顶部「服务环境」可切回本机，也可打开「日志记录」查看访问日志和同步记录。显式关闭远程面板会请求终止服务端会话。断开客户端通常保留服务端会话，服务器重启会结束内存会话。断开前保存文件，等待工作区及草稿同步完成。草稿同步不会改写原文件。

在「服务环境 → 管理服务器…」中选中服务器，点击「标签图标颜色」。可从 10 种预设颜色中选择，也可以拖动调色盘或输入六位十六进制色值。点击「应用」后再点「保存」，该服务器所有工作区的标签图标会一起更新。颜色仅保存在此设备。选择「恢复默认」并保存，即可重新跟随主题。

## 配置、升级与回退

预览安装包和 `cargo run --release` 使用 `~/.qterm-gpui`，自定义路径保存在 `~/.qterm-location.gpui.json`。首次启动不会自动接管旧版数据。

`make dev`、`mise run dev` 和默认的 `cargo run` 启动 Qterm Dev，窗口带 `DEV` 标记。开发版使用 `~/.qterm-gpui-dev`，自定义路径保存在 `~/.qterm-location.gpui.dev.json`。之前的开发数据保留在原目录，首次启动新开发版时不会自动导入。

`--config-dir <绝对路径>` 选择独立目录，不修改默认位置。`--smoke` 始终使用临时目录。不要让多个版本同时写同一目录。早期正式版没有目录互斥保护。

- 迁移前退出旧版并备份。在「系统设置 → 通用」中使用「创建备份」或「合并配置」，也可以选择下次启动目录。切换位置不会搬移文件。请保护备份中的凭证与连接信息。
- 保留旧程序和独立数据。升级时先保存编辑、结束需要关闭的会话、退出程序，再解压新包或运行新版 MSI。相同版本号的候选 MSI 可以覆盖安装。用 `--config-dir` 指向备份的副本，核对主机指纹、工作区和凭证，再决定是否切换。
- 回退时退出预览版，使用旧程序及原目录。MSI 阻止直接降级，请先卸载新版预览，再安装较早的预览版。若在副本中产生新修改，先另存并核对。不要直接用旧备份覆盖正在使用的凭证库。本地活动 PTY 不跨进程迁移。
- MSI 可在 Windows 的「已安装的应用」中卸载 **Qterm GPUI Preview**。便携版仅移除预览程序和手动添加的启动项。配置和备份保留，按需单独处理。

### 本机与服务端之间同步配置

升级配套的客户端和服务端，先在两个环境中设置主密码。进入已连接的服务端环境，在「系统设置 → 通用 → 配置同步」选择「同步到本机」或「同步到服务端」。本机环境中两个方向均禁用。仅 HTTPS 和回环地址允许同步。

1. 默认选择连接配置，可选凭证和网络规则。输入本机主密码、服务端连接密码和服务端主密码。已登录、已解锁或已信任的设备也要重新验证。
2. 在预览中逐条勾选。缺少跳板机、凭证或所属连接时，按提示补选依赖。新连接未携带凭证时需要重新绑定。服务端不支持 SSH Agent。同步网络规则不会启动监听，更新正在运行的规则前请先停止它。
3. 同名但内容不同、两端分别修改或目标已删除时，默认保留目标。也可选择覆盖或另存。确认后只提交新增和更新，不会传播删除。目标端使用自己的凭证库重新加密凭证。主机信任、工作区、登录信息和环境设置保持独立。
4. 同步卡片显示上次成功时间。点击标题栏的「日志记录」或通过「服务环境 → 日志记录」打开「同步记录」，可按方向查看本机与当前服务端最近 30 次成功同步。服务端连接中断且结果不明确时，重新验证后核对预览再继续。

在 `crates/` 执行 `cargo build --locked -p qterm-server` 后，可在 `desktop-gpui/` 执行 `cargo test --locked -p qterm-runtime --test configuration_sync -- --ignored`。有图形桌面时还可执行 `cargo test --locked -p qterm-desktop --test server real_window_sync -- --ignored`。测试使用临时目录和回环服务，支持用 `QTERM_TEST_BINARY` 指定测试服务端路径。

### 旧版数据

- 旧 Tauri 工作区中的 `type: "web"` 面板保留为可关闭的占位。关闭只会修改布局。GPUI 不加载网页、代理和旧标签，也不会删除原目录下的 `cache/web-profiles/`、`cache/web-tabs/`。这些目录可能含登录信息。配置备份排除缓存，需要回退时请保留停机时的原始副本。
- 旧浏览器存储中的服务记录不会导入。请在「服务环境」中重新添加来源并登录。远程服务上的配置和会话独立保留。
- 若程序提示旧版凭证库不支持迁移，请先确认仍能在原版中访问凭证，并保留独立备份。清除后需要重新初始化凭证库并重新录入凭证。

## 从源码运行

退出安装版后，在仓库根目录执行 `mise run install-local` 可从源码构建并安装或更新 Release 版。Windows x64 需要 WiX 3，使用与发布版相同的当前用户 MSI 更新 **Qterm GPUI Preview**。macOS 默认安装到 `/Applications/Qterm GPUI.app`，与 `Qterm.app` 并存。两者默认使用 `~/.qterm-gpui`。预览安装计划、指定工具路径和回退说明见[开发指引](../docs/DEVELOPMENT.md#从源码安装和更新)。

进入源码的 `desktop-gpui` 目录。使用这里的 `rust-toolchain.toml`，执行 `cargo run --locked -p qterm-desktop`。可加 `-- --smoke`。打包使用 Python 3.10 以上（macOS 也支持 3.9），从仓库根运行 `python scripts/package-gpui.py --verify-window`。Windows 如需安装包可加 `--msi`，需要 WiX 3。候选包默认输出到 `desktop-gpui/target/candidates`，不会自动安装或发布。

可将环境变量 `QTERM_SMOKE_SCENE` 设为 `tui` 再运行 `--smoke`。Windows 用系统目录中的 Microsoft Edit 打开临时文件，验证输入、缩放、保存、退出和返回命令行。Unix 需要 tmux 和 vim.tiny。测试完成后清除此环境变量。

在图形桌面上，先在 `crates/` 构建 `qterm-server`，再在 `desktop-gpui/` 运行 `cargo test --locked -p qterm-desktop --test server terminal_file_paste -- --ignored`。测试使用临时服务器和真实终端，检查路径插入、后续输入顺序和气泡自动消失，不会读写系统剪贴板。

运行 `cargo test --locked -p qterm-desktop --test server matching_block_ids -- --ignored --nocapture` 可用两个临时服务器验证跨环境外观共享、锁定和终端策略隔离、文件草稿隔离及重新登录。

同样准备好服务端和图形桌面后，运行 `cargo test --locked -p qterm-desktop --test server real_window -- --ignored --nocapture`，检查 HTTP 登录、断开、凭设备密钥重连、主密码锁和退出登录。窗口测试使用临时配置和模拟凭据存储。

Linux 开发者可以在隔离测试账号下运行 `cargo test --locked -p qterm-runtime --test openssh -- --ignored --test-threads=1`。需要 `/usr/sbin/sshd`、`ssh-keygen`、已存在的 `/run/sshd` 和可登录的 `$USER`。测试在临时目录生成密钥和独立配置，仅监听回环随机端口，验证直连、两级跳板、拒绝陌生指纹、重连和主机换钥阻断。无需修改系统 SSH 配置。

源码、许可证与问题反馈见 [Qterm 项目](https://github.com/qiubai-lab/Qterm)。包内 `dependencies.json` 列出本平台运行依赖的版本与许可证元数据。Linux 归档中的 `LICENSE-zed-xim` 保留 XIM 客户端的 MIT 许可。
