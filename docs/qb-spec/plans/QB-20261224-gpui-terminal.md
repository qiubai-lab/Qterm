---
id: QB-20261224-gpui-terminal
tier: strict
status: in-progress
created: 2026-12-24
updated: 2026-12-25
---

# Qterm GPUI 桌面端与纯 API 服务重构计划

基线为 `f4a755e`。修订目标为 GPUI 原生桌面端和只提供远程 API 的 Qterm Server。替代上一版保留浏览器工作台、远程页面和 Node 画面组件的长期方案。已确认永久移除 Web Block。本文保留分期与发布门槛，实际代码与验收状态以[实施记录](../evidence/QB-20261224-gpui-terminal/README.md)为准。

勾选项表示本工作树已实现并有相应的本地验证。未勾选项包括尚缺实机验证的功能。S2、P4 和 P7 的分项结果、已知限制与复测方法见[实施记录](../evidence/QB-20261224-gpui-terminal/README.md)。第 5 节保留原评审拆分，未据此发布版本。可直接查看 [52 张真实窗口截图](../evidence/QB-20261224-gpui-terminal/gallery.md)。

## 1. 交付边界与决策

**桌面统一使用 GPUI，服务器只提供 API。** 先下线服务端的浏览器入口，再分别迁移远程客户端和服务端画面解析。两项可独立交付。现有 Tauri 客户端作为过渡和兼容性参照。

```text
GPUI 工作区
├─ 本机环境 → runtime → qterm-core → 本地 PTY / 直连 SSH
└─ 服务器环境 → qterm-client → HTTPS / WSS → qterm-server
                                             ├─ qterm-core → 服务端 PTY / SSH
                                             └─ Rust 画面进程 → 断线期间维护状态

qterm-terminal 由桌面和画面进程分别调用，无 GPUI、WebView 或 Node 依赖
```

| 边界 | 最终目标 | 不在本次默认删除范围 |
| --- | --- | --- |
| 服务端 | 移除 HTML、前端静态资源、React、Vite、xterm 和 Node 运行要求 | Axum、HTTP API、WebSocket、鉴权、会话保留、健康检查与部署配置 |
| GPUI 桌面 | Rust 直接调用远程 API，不加载工作台网页，主程序不依赖 Tauri、WebView、JS 或本地转发服务器 | 旧桌面在迁移期继续独立发布，直至 M4 |
| 内嵌网页面板（Web Block） | 默认无 WebView 的发行包中不加载网页引擎。旧布局保留只读占位和原数据 | 永久下线。允许用户确认后用系统浏览器打开 HTTP(S) 链接 |
| 官网和 Demo | 独立站点与构建任务，不能进入桌面或服务器产物 | [官网](../../../site/) 和 [演示代码](../../../src/demo/) 的前端源码、开发测试工具 |

**访问边界** 下线网页意味着服务器不再分发浏览器工作台。HTTP 客户端仍能请求公开端点，持有效凭证的兼容客户端仍可使用 API。若产品另要求只允许登记的设备访问，应单独设计设备准入与撤销机制。不能依赖 User-Agent、Origin 或无首页来证明客户端身份。

| 里程碑 | 用户能完成的任务 | 发布限制 |
| --- | --- | --- |
| M1，P0–P2 | 在原生窗口输入中文、运行本地 TUI、滚动历史、拖动窗口 | 隔离开发版，只用合成数据和本地测试环境 |
| M2，P3–P4 | 安全连接 SSH，完成终端搜索、粘贴、链接和通知流程 | 内测版，只用独立测试配置 |
| S1，独立兼容验证 | 旧桌面仍可连接只提供 API 的服务 | 不再分发网页。S1 的历史 Node 画面进程只用于兼容性测试，实际候选服务直接交付 S2 |
| M3，P5–P6 + R1 | GPUI 在本机和多台服务器使用终端、分屏、锁定、恢复布局 | 可接过渡服务，完整桌面版仍为 Tauri |
| S2，P1 后独立验证 | 无 Node 的 Rust 服务可离线维护终端并恢复画面 | 与旧桌面和 GPUI 的双向兼容验收后发布 |
| M4，P7–P8 | 现有用户从完整桌面版升级，继续使用跨面板和远程工作流 | 整套桌面应用验收通过后才切换默认版本 |

- **迁移单位选独立进程。** GPUI 自己拥有窗口、焦点、输入法和绘制。避免先把原生表面塞进 Tauri WebView 的每个分屏，从而同时维护两个坐标系、遮挡、IME 和焦点路由。预览版自行开会话，不接管运行中的 Tauri 会话。需要直接在旧窗口内混排时，应先单独验证原生子窗口方案并重新估算。
- **复用现有 Rust 核心。** [共享工作区](../../../crates/Cargo.toml) 已包含 `qterm-core`、`qterm-protocol`、`qterm-server`。[Tauri 组合根](../../../src-tauri/src/lib.rs) 也在使用它们。不重建 SSH、PTY、SFTP、凭证库或存储层，不改变服务端协议。
- **保留 v1 HTTP 和 WebSocket 接口。** [现行服务](../../server-runtime.md) 已具备工作区、文件、Git、网络、锁定、接管和保留会话能力。首轮不同时改为 gRPC、自定义 TCP 或另一套认证。去除网页后仍需逐项保护 API 权限。
- **终端引擎。** [GPUI](https://gpui.rs/) 0.3.0 负责窗口和绘制。当前使用 [alacritty_terminal](https://docs.rs/alacritty_terminal/latest/alacritty_terminal/)  0.26.0 的网格、解析与历史能力，早期可行性参考 [Zed 的依赖组合](https://github.com/zed-industries/zed/blob/main/crates/terminal/Cargo.toml)。P1 验证协议和字符宽度，失败时只调整引擎适配层，保留 GPUI 方向。暂不引入整套组件库。

## 2. 代码落点与运行时职责

仓库根新增独立 Cargo 工作区 `desktop-gpui/`，与 `src-tauri/` 并列，包含 `app`、`runtime`、`clipboard` 及独立锁文件。原因是 `pnpm check:server` 对 `crates/Cargo.toml` 执行全工作区测试和 Clippy，图形依赖混入会扩大无头服务的构建要求。桌面按 path 引用无图形的共享 crate。新增共享 crate 放在现有 `crates/` 中，按实际使用者声明依赖，服务端不反向依赖桌面。

| 现有依据 | 当前实现 | 职责 |
| --- | --- | --- |
| [terminalView.ts](../../../src/terminal/terminalView.ts)、[terminalLayout.ts](../../../src/terminal/terminalLayout.ts) | `crates/qterm-terminal/src/` | 无窗口的 VT 适配、网格、历史、选择、搜索、尺寸和可见行快照。隔离第三方类型 |
| [useTerminalWorkspaceController.ts](../../../src/workspace/useTerminalWorkspaceController.ts)、[terminalInputScheduler.ts](../../../src/terminal/terminalInputScheduler.ts) | `desktop-gpui/runtime/src/` | 每个 Block 的连接代次、任务、事件排序、背压和取消。通过窄适配器调用现有 manager |
| [TerminalPanel.tsx](../../../src/terminal/TerminalPanel.tsx)、[terminalTheme.ts](../../../src/terminal/terminalTheme.ts) | `desktop-gpui/app/src/terminal/` | GPUI 文本绘制、滚动、命中、IME、搜索栏、上下文菜单、终端头部 |
| [model.ts](../../../src/workspace/model.ts)、[reducer.ts](../../../src/workspace/reducer.ts)、[workspaceSaveQueue.ts](../../../src/workspace/workspaceSaveQueue.ts) | `desktop-gpui/app/src/workspace/` | 每个环境一份工作区文档、布局变换、焦点、保存队列。纯模型与 GPUI 视图分文件 |
| [旧版远程服务选择](../../../src/remoteRuntime/services/)、[服务协议](../../../src/server/sessionTransport.ts) | `crates/qterm-client/src/` | 无 UI 的 API 客户端。登录、连接、订阅与传输按能力分模块，公共报文按需放入 `qterm-protocol` |
| [画面管理](../../../crates/qterm-server/src/screen_worker.rs) | `crates/qterm-server/src/screen_worker/` | 进程监管、快照编码、故障恢复和有界重放。依赖无图形的 `qterm-terminal` |
| [Tauri 原生适配器](../../../src-tauri/src/infrastructure/mod.rs) | `desktop-gpui/app/src/platform/`、`desktop-gpui/clipboard/src/`、`app/src/terminal/attention.rs` | 剪贴板、通知、外链、文件对话框、窗口和系统菜单。窗口自测隔离副作用，另用独立 X11 和 D-Bus 验证平台请求 |
| [现有分层](../context/ARCHITECTURE_SPEC.md) | `crates/qterm-core/src/` | 跨宿主的领域规则、用例、端口和基础设施。真实复用点出现才提取，禁止导入 GPUI 或 Tauri |

`app` 的组合根只装配服务、Tokio 和窗口。共享用例不能依赖 `src-tauri` 的 State、Channel 或 AppHandle。已有 Tauri 调用与服务器 API 继续可用。初期不修改基线热点 `TerminalPanel.tsx`、`LayoutView.tsx`，行为样例放相邻测试或独立夹具。

### 数据流与生命周期

```text
键盘 / IME / 鼠标 / 粘贴 → 每会话有序输入 → LocalSessionManager 或 SshSessionManager
                                                        ↓ 原始字节
GPUI 可见面板 ← 合并重绘通知 ← 可见行快照 ← 串行解析器 ← 有界输出队列
                                       └→ 受策略约束的应答、目录、剪贴板和通知
工作区文档 ← 布局操作与可保存字段           会话表 ← 连接状态、代次与错误
```

1. 以环境、Block ID、连接代次定位运行时。发起连接前先登记代次和输出接收端，允许首批数据早于会话 ID 返回。关闭或换目标先使旧代次失效，再取消任务、处理迟到的连接结果并幂等释放旧会话。
2. 每个网格一个写入者。远程保留会话由服务器维护权威状态并负责协议应答，客户端网格仅供显示与交互，无权重复应答。输出、重置与尺寸变更有序处理。后台标签持续解析，停掉不可见绘制，重现时按最新字体和尺寸完整刷新。允许合并失效通知，禁止用跳过原始字节换帧率。渲染时不持有跨帧网格锁，不逐帧复制全部历史。
3. 本地 PTY 读线程和 SSH 异步任务的输出回调均为同步入口。分别验证可取消的有界等待和异步背压，不能在 GUI 或 Tokio 工作线程上阻塞等待队列。若 SSH 入口无法限流，单独改造共享输出端口并保留原适配器，等待时仍须能关闭。接收失败时显式报错和释放，禁止静默截断或无限扩容。
4. 区分输入队列、尚未接收的输出、滚动历史和 GPU 缓存。当前 [未挂载输出暂存](../../../src/workspace/workspaceRuntime.ts) 为 256 KiB，本地桌面 xterm 历史为 8,000 行。前者仅作压力用例参照，后者作为桌面兼容起点。服务端会话另遵循原有限额。

## 3. 实施顺序

以下为一名熟悉项目的全职工程师的初步净开发人周，包含相邻测试，未计硬件等待、签名和外部评审。P2 和 P4 后按实测重估。各阶段先提交可独立验证的功能，再扩展下一项。

**依赖关系** 桌面主线 P0 → P1 → P2 → P3 → P4 → P5 → P6。S1 可在 P0 后先行。R1 在 S1 与 P3 后开始，工作区部分随 P5 集成。S2 在 P1 后与桌面主线并行验证。P7 迁移余下业务，P8 必须等 S2、R1 和 P7 验收。

### P0 · 固定现状与比较方法（0.5–1 周）

- [x] 记录现有发行构建、工具链、系统、GPU、驱动、DPI、字体和终端设置。保存三套主题下的单窗、四分屏、搜索、连接中、密钥确认、锁屏截图。只用虚构主机与合成输出。
- [x] 从 `TerminalPanel.test.tsx`、`terminalLayout.conpty.test.ts`、`terminalInputScheduler.test.ts`、工作区 reducer 和 SSH 用例建立行为清单。分开记录产品保证、xterm 特有表现和已知缺陷。
- [x] 建立可重复回放的字节、尺寸、输入和期望结果夹具。用真实 xterm 解析器导出网格、属性、光标、模式和应答，界面副作用单独记录。测量第 4 节基线。

**通过条件** 同一夹具重复回放能产生相同逻辑结果，能定位第一处偏差。基线缺失的平台标为未测，不推算结果。

### S1 · 关闭浏览器工作台，交付只提供 API 的服务（0.5–1 周）

在 P0 固定兼容基线后即可独立发布，无需等待 GPUI。旧桌面由 [RemoteMember](../../../src/remoteRuntime/desktop/RemoteMember.tsx) 引用随包编译的 `ServerApp`，再通过本地代理访问服务器。旧桌面的 [服务选择](../../../vite.config.ts) 仍依赖 `src/remoteRuntime/services` 与 `src/server/services`。已用基线桌面分别验证 S1 和 S2，见[兼容矩阵](../evidence/QB-20261224-gpui-terminal/README.md#远程兼容组合)。

- [x] 删除 [router.rs](../../../crates/qterm-server/src/router.rs) 的 `ServeDir` fallback、[config.rs](../../../crates/qterm-server/src/config.rs) 的 `assets`、`QTERM_ASSETS_DIR` 和相应测试构造字段。取消不再使用的 `tower-http/fs`。保留 `/healthz`、`/api/v1/*`、访问审计、请求体上限、禁缓存等保护。根路径、HTML、JS、旧资源 URL 和未知路径返回 404，不重定向、不回退到登录页。
- [x] 在 [Dockerfile](../../../Dockerfile) 和 [server.yml](../../../.github/workflows/server.yml) 中取消 `build:web` 与 `dist-web` 的生产和分发。保留旧桌面和对照测试仍需的类型与工具。本次 S1 与 S2 一起交付，已移除中间的 JS 画面构建、Node 和浏览器入口。
- [x] 修改 [Compose 验收](../../../scripts/test-server-compose.py) 中读取首页与脚本的断言，清理本机和集成脚本的旧资源路径。更新部署、反代、升级说明及站点文案，要求运维停掉独立静态目录映射、清缓存。说明历史缓存页面与旧客户端仍可能按协议请求 API。
- [x] 测试有效/无效登录、未认证业务请求、错误来源、WebSocket 升级、接管、锁定、文件下载、旧 Tauri 远程终端重连和健康检查。确认 `/auth` 仍返回旧桌面校验的 `runtime: "web-server"` 及 `protocolVersion: 1`，名称清理留给未来协商版本。

**通过条件** 新镜像不包含工作台 HTML/JS 静态站点，浏览器打开服务地址没有操作界面，旧桌面仍可使用各类远程 Block。S1 仍有仅在服务端执行的 JS 画面进程，不能在此宣称零 Node。

### P1 · 独立 GPUI 窗口与终端引擎试验（1–2 周）

- [x] 新建 `desktop-gpui/Cargo.toml`、`app` 和共享的 `crates/qterm-terminal`。核对仓库 Rust 工具链、三平台系统依赖与许可，锁定实际可编译版本。同步将新增源码根加入 [尺寸检查](../../../scripts/check-source-size.mjs) 及其测试，新增独立 CI，不修改正式发布流程。
- [x] Windows x64、Linux x64 启动真实窗口。对照中文、组合字符、Emoji、图标、框线、颜色、反色及光标。网格和鼠标命中使用同一坐标换算，Linux 在虚拟 4K 150% 下验证。
- [ ] macOS ARM64 和 Intel 的实际窗口、字体和输入。两种架构的 Rust 类型检查不代替这一项。
- [x] 使用 P0 夹具验证 UTF-8 任意分片、软折行、备用屏、滚动区、终端查询应答、OSC 7/8/52 和 BEL。检查引擎能否在副作用发生前保留原始字段、限制长度、拒绝读剪贴板。确认结果后才固定接口。
- [x] Linux 虚拟机验证 X11 和 Wayland、无显示器时错误退出、关闭重试与最终写入。Windows 验证窗口位置和尺寸恢复。无窗口服务验证半包、备用屏、鼠标模式、快照与重连。
- [ ] 在实体多显示器、Windows 远程桌面和休眠唤醒后复查恢复、缩放和图形初始化。

**通过条件** 三平台分别留下启动证据，至少一台目标 Windows 设备完成输入法与缩放实测。引擎能回放且无未解释的关键差异。图形不可用时提供明确退出路径，旧桌面仍可启动。快照不兼容会阻断 S2 切换，本地终端实验可继续。

### S2 · 将服务端终端画面进程迁移到 Rust（3–6 周，P1 后）

基线版本的 worker 使用 `@xterm/headless`、`@xterm/addon-serialize` 生成可恢复的终端状态，还要在无客户端时回复终端查询。移除页面不会消除这项工作。仅转发 PTY 字节会丢失离线应答、断线续接和慢客户端恢复能力。

1. **建立兼容测试。** 从 [现有 worker 测试](../../../scripts/server-screen.node-test.mjs)、[恢复逻辑](../../../crates/qterm-server/src/screen_worker/recovery.rs) 和 [会话附着](../../../crates/qterm-server/src/retained_session.rs) 固定 `create/write/resize/snapshot/restore/destroy` 的私有协议。新旧解析器离线读取相同合成数据。比较重放后的网格和后续输入结果，禁止把两套应答都发给实际 PTY。
2. **共用解析代码，分开状态。** 在 `crates/qterm-terminal` 实现无窗口网格与 VT 解析，在 `qterm-server` 里增加独立的 Rust 画面子进程入口，优先尝试同一可执行文件的 `screen-worker` 子命令。沿用 [process.rs](../../../crates/qterm-server/src/screen_worker/process.rs) 的私有 stdio、超时、退出回收和故障隔离。子进程不启动监听器、不读取服务凭证。另设解析内存预算和超限恢复测试，Rust 不会继承 Node 的堆限制。
3. **先验证快照，再切实现。** 网络 v1 继续发送旧客户端能消费的 VT 快照。验证主/备用屏、历史、软折行、光标与属性、滚动区、终端模式、鼠标编码、目录、半个 UTF-8 字符及未闭合转义序列。私有恢复检查点可以比发给客户端的快照更完整。不能假设引擎自带与 xterm 等价的序列化器。验证失败就保留 S1 解析器，另评估兼容编码或经协商的新协议，不静默降级成日志回放。
4. **保持单一应答方。** 服务端按现有锁边界切分快照和后续增量，客户端掉线时继续解析。恢复时不重复发送已处理的查询应答，不回放用户输入、剪贴板写入、通知或链接。保留每屏 500×300 上限、2,000 行与 65,536 历史单元格双重限制、尾部恢复缓冲上限和画面不可用/丢失的可见错误。
5. **按故障验收切换。** 改造 [画面恢复测试](../../../scripts/test-server-screen-recovery.py) 识别 Rust 子进程，验证超时、异常退出、检查点恢复、超限和 PTY 存活。先在测试构建选择后端，发布后不在运行中切换活动网格。
6. **清理依赖。** 验收通过后才移除服务镜像中的 Node 阶段、`/opt/qterm/bin/node`、`QTERM_NODE`、`QTERM_SCREEN_WORKER`、`dist-server` 和 JS worker 构建。同步修改 [容器检查](../../../scripts/server_container_runtime_checks.py) 中要求私有 Node 存在的断言。将服务端 CI 的 Rust 检查改为直接调用 Cargo，保留 Python 集成测试。旧桌面、对照测试和官网仍需的前端工具另行管理。

**通过条件** 全新服务镜像仅从 Rust 服务源码构建业务程序，无 Node、前端产物或图形库要求。离线运行 TUI 后重新附着，旧桌面和 GPUI 都能恢复并继续操作。服务端重启后按现有语义报告会话失效，不承诺跨重启续接。

### P2 · 本地 PTY 闭环（2–3 周，M1）

- [x] 建立 `runtime`，对照 [local_session.rs](../../../src-tauri/src/commands/local_session.rs) 接入 [LocalSessionManager](../../../crates/qterm-core/src/infrastructure/local/pty.rs)。在工作区、终端设置和有效行列就绪后启动一次，阻塞启动放工作线程。验证初始目录、OSC 7、免历史 Bash、退出与重启。
- [x] 键盘组合、鼠标、滚动、选区、复制和中文预编辑。Linux XIM 与真实 Fcitx5 拼音检查单次提交、取消、英文恢复及搜索框隔离。100% 与 150% 下分别测量候选窗位置。复现并修复组合中切换分屏导致新终端收到旧候选词的问题。两组各连续三轮核对独立 PTY 的实际输入。
- [x] [Windows IMM](../evidence/QB-20261224-gpui-terminal/reproduce.md#windows-输入法) 验证合成消息、提交、取消、分屏切换、搜索隔离和候选窗定位参数。十种提示符长度均通过。
- [ ] Windows 与 macOS 的真实拼音选词、候选窗显示、跨显示器移动和窗口焦点恢复。
- [x] Windows 本地 ConPTY 先复现当前 120ms 停稳、排空已收输出、提交最终尺寸和旧计时器失效逻辑。Unix 与 SSH 走即时适配。分别验证清屏、长行折返、合法重复行、持续输出和隐藏再显示。沿用 [回归说明](../../conpty-resize-testing.md) 的对照方法，新增原生端验证，不能只跑旧探针。
- [x] 运行交互式 Shell、Vim/Neovim 和持续日志。反复开关、模拟慢消费者、启动时关闭、满队列时退出，检查子进程、线程和内存。

**通过条件** 可连续完成打开、输入、运行 TUI、缩放、恢复、退出。输入不重复、网格无新增错行、队列有界、关闭无残留。120ms 是缓解措施，不能宣称已解决全部竞态。[有序缩放原型](QB-20260904-conpty-ordered-resize.md) 仍须独立通过 G0，禁止顺带替换生产 ConPTY。

### P3 · 单面板 SSH 与安全边界（2–3 周）

- [x] 从 [session.rs](../../../src-tauri/src/commands/session.rs) 的 `build_connect_request` 追踪 profile、凭证解析、`prepare_route` 和终端设置。用测试固定行为后，把两种桌面都需要的编排下沉到共享用例或适配器。DTO 转换仍归原宿主，具体 SSH 请求类型留在基础设施边界。
- [x] 用隔离的连接配置实现 Block 目标选择、密码、Agent、已存凭证、逐跳进度和断开重连。保留 `SessionPurpose::Terminal`、初始目录、远端 Shell 集成及免历史设置。连接管理中的浏览和编辑不能发起连接。
- [x] 每跳验证主机密钥。未知密钥先登记待确认请求，再显示节点、来源与指纹，允许接受、拒绝、取消。已知密钥变化必须阻断。切换目标时清除旧确认框，迟到的接受动作无效。
- [x] 启动时凭证库锁定，使用已有解锁、有效期与清理逻辑。私钥、派生密钥、明文密码不得进入会话快照、工作区文件、诊断或日志。桌面凭证锁定与终端遮罩分别验证，锁定凭证不结束既有会话。

**通过条件** 测试替身覆盖各跳失败、取消、认证过期、连接中关闭和旧输出迟到。隔离 OpenSSH 环境验证直连、多跳、未知密钥拒绝与接受、变更阻断。未执行的真机测试列为待验，不以模拟通过代替。

### R1 · GPUI 原生远程终端（2–4 周，P3 和 S1 后）

R1 可以对接 S1，和 S2 独立推进。复用 [代理的上游限制](../../../src-tauri/src/infrastructure/remote_runtime/proxy.rs) 与 [WebSocket 连接处理](../../../src-tauri/src/infrastructure/remote_runtime/socket.rs) 的行为。新客户端直接发请求，无需本地 HTTP 监听、iframe、JS 桥或浏览器存储。

- [x] **登录与环境隔离。** 每台服务器独立持有固定 endpoint、HTTP 客户端、内存 Cookie、clientId、accessKey、取消作用域和会话清单。禁止跟随跨来源跳转，按既有规则校验 TLS 与 Origin。普通受保护 HTTP 携带现有证明头，WebSocket 在握手及首帧遵守各端点的证明规则。沿用登录、在线状态、恢复、独占接管、注销、限流与审计，秘密不进入日志或工作区。
- [x] **区分三条会话路径。** 桌面本地 PTY 和直连 SSH 仍由本机 manager 负责。连接 Qterm Server 时，`/local/sessions` 指服务器本地 Shell，`/sessions` 可由服务器发起 SSH。文件系统、凭证和主机信任归所属环境，严禁失败后偷偷回落到桌面本机。
- [x] **恢复状态机。** 对照 [sessionTransport.ts](../../../src/server/sessionTransport.ts) 与 [retained_socket.rs](../../../crates/qterm-server/src/retained_socket.rs)，新增连接握手用 version 1，查 `/runtime/sessions` 后通过 `/runtime/attach` 以 version 2 重新附着。区分握手版本和 HTTP API 版本。收到 ready 按服务端尺寸重置，逐块消费快照，按实际消费字节及时 ack，不能等到 restored 才确认，否则超出 256 KiB 窗口会停住。排空 restored 前的字节后才允许输入，按序应用 geometry。resync 重新附着，断线不缓存或重发键盘输入。
- [x] **访问与锁定。** 服务器锁状态未知时隐藏工作区并暂停业务访问。锁定或被接管后停止数据连接、订阅、重连与旧任务提交，保留服务端进程及允许保留的草稿。解锁后重新查清单。断开环境、关闭 Block 和网络中断分别处理，不能把掉线映射成销毁会话。
- [x] **工作区同步。** P5 接入各环境自己的工作区、面板草稿、版本冲突处理和标签聚合。断开前提交可保存变更，失败时提示。所有回调携带环境和代次，验证两台服务器上同名工作区、相同 Block ID 不串线。

**通过条件** 同时打开本机与两台服务器，覆盖登录、恢复、接管、锁屏、慢消费、断网、服务器重启和主动关闭。抓取测试请求路径确认没有取回工作台 HTML 或经过本地代理，不记录认证头和终端内容。

### P4 · 终端交互和协议兼容（2–3 周，M2）

| 任务 | 对照入口 | 可观察验收 |
| --- | --- | --- |
| 输入与粘贴 | `terminalInput.ts`、`terminalInputScheduler.ts`、`commands/clipboard.rs` | 文本与二进制鼠标报告有序。异步粘贴预留位置，后续按键不超车。长文本或多行需确认，取消不写入。验证 bracketed paste、图片/文件暂存、失败清理与关闭取消 |
| 复制与选择 | [剪贴板规则](../../terminal-clipboard.md)、`useTerminalCopy.tsx` | 有选区复制，无选区 Ctrl+C 交回终端。鼠标报告模式能强制选择，宽字符和折行复制正确 |
| 搜索和菜单 | `terminalSearch.ts`、`TerminalContextMenu.tsx` | 搜索上一个/下一个、计数、无结果、滚动定位、清屏和换目标重置。键盘可开菜单，退出后恢复终端焦点 |
| 目录、链接与标题 | [协议范围](../../terminal-command-integration.md)、`terminalExternalLinkRequests.ts` | OSC 7 依设置更新当前目标目录。OSC 8 和普通链接只接受合法 HTTP(S)，经用户确认才打开。禁止远端改标题或恢复已移除的进度与命令标记 |
| OSC 52 | `terminalOsc52.ts` | 只接受空目标或 `c`，规范 Base64、有效 UTF-8、解码上限 1 MiB。空内容清空，查询、畸形和超限忽略。顺序写入，失败不阻塞后续输出 |
| 通知 | [通知规则](../../terminal-notifications.md)、`src/terminal/notifications/` | BEL、OSC 9 文本、OSC 777 只处理实时流，排除数字子命令。按代次隔离、聚焦清未读、限流与正文偏好生效，恢复画面不重发 |

- [x] 对 [引擎事件](https://docs.rs/alacritty_terminal/latest/alacritty_terminal/event/enum.Event.html) 明确允许列表。拒绝程序发起的剪贴板读取，验证原始 OSC 52 后只允许一个写入路径。缺失的扩展协议使用有界流式观察器，处理跨包及终止符，不修改网格输入。
- [x] 使用内存替身验证拒绝路径和会话切换。Linux X11 实测 xclip 双向传递、1 MiB 边界、拒绝查询、多行取消与确认。检查实际 D-Bus 请求隐藏正文、通知服务缺失时焦点和输入恢复。tmux、Vim 通过真实 PTY 测试。
- [ ] 补充 Windows、macOS 系统剪贴板和原生通知中心授权、拒绝与重试的实机矩阵。

**通过条件** 表内无未处理的安全和输入顺序差异。完成一次从本地到 SSH 再返回本地的完整操作，旧输出、链接确认、粘贴任务、搜索和未读状态不串会话。

### P5 · 工作区、分屏和持久化（2–4 周）

- [x] 按 `Workspace → Block layout` 迁移树操作、分隔条、拖拽预览、活动面板、标签重排及批量关闭。顶部一标签对应一个工作区，每个环境最多 10 个。复用 reducer 测试输入，比较 TS 与 Rust 操作后的树、活跃项和最近使用记录。
- [x] 移动或重新挂载同一 Block 保留会话、历史和选择。切工作区只改变可见性与焦点。关闭工作区级联释放子会话，保留最后一个有效工作区。切目标必须新建代次。
- [x] 通过核心 `workspace_service` 和现有仓储读取副本。`schemaVersion: 10` 继续支持 Terminal、Files、Git、Network、最近列表和旧 `type: web` 节点。旧节点只有可关闭的占位，无网页操作。未知版本拒绝写回，不能用空工作区覆盖。
- [x] 模拟连续保存、慢写、失败和退出。工作区文档按序提交，退出前处理未完成保存，独立的历史 Web 缓存不读不写，旧保存不得覆盖新结果。不得写入 session ID、网格、任务、监听器、临时凭据和锁状态。验证旧版读取新保存的测试副本。
- [x] 对照 `useTerminalLock.ts`、`useTerminalAutoLock.ts` 迁移空闲计时与锁屏。先锁凭证库，遮蔽工作区并阻断输入、快捷键和辅助技术访问，保留顶部切换和窗口操作。解锁恢复焦点，不中断后台任务。

**通过条件** 混合布局往返无字段丢失，旧版可继续编辑。四分屏持续输出时切标签、移动、关闭、锁定和解锁，后台命令不中断，关闭的会话不复活。保存失败可重试且上一个有效文件可读。

### P6 · 视觉一致性、性能和预览版（1–2 周，M3）

- [x] 映射 [现有三套主题](../../../src/app/styles/themes/) 的终端 ANSI、选区、焦点、工作区与状态色，复用 [图标语义](../../../src/components/Icon.tsx)。以当前设置读值和实际截图校准，保留紧凑标题栏、右侧工具轨和面板头常驻操作。字号或主题改变时刷新后台存活视图。
- [x] 窄窗、失焦、连接中、密钥拒绝、锁定、键盘焦点和弹窗恢复。Windows UI Automation 检查读屏树和密码遮蔽，取消原生文件选择后保留草稿。
- [ ] 验证真实读屏软件、系统高对比度模式和辅助设置变更、跨屏缩放，以及 macOS 文件选择器。Linux 已通过 GTK 保存取消和门户缺失两项。
- [x] 同机记录 1080p 输入与绘制、1 / 20 会话静置、100 MiB 连续输出和 100 次会话循环。单独计时解析、快照、整形与提交。保留独立身份、配置路径、退出与回退说明。
- [ ] 完成第 4 节剩余的实机矩阵和物理 4K 性能测量，确认静置线程切换率与 CPU 差异是否可接受。

**通过条件** 核心终端流程全部可用，安全、数据和性能门槛通过，三平台证据齐备才称跨平台预览。此时单独评审是否进入 M4。若仍有整套工作台依赖未解决，继续提供独立预览版。

### P7 · 补齐完整工作台（仅 M4，拆分立项）

每条工作流独立交付、验证、回退。GPUI 复用一套界面，按环境选择本机用例或 `qterm-client`。能力以目标环境为准，服务器不支持的入口明确禁用，不能用本机同名功能代替。

| 顺序 | 范围与现有入口 | 退出条件 |
| --- | --- | --- |
| 7A | `src/components/dialogs/`、`src/app/`、`src-tauri/src/commands/` | 连接分组、跳板、SSH Config、凭证完整生命周期、恢复文件、设置、配置目录与合并、首次引导可用。系统面板异步打开和取消，父表单草稿不丢 |
| 7B | `src/files/`、`src/editor/`、`src/git/`、`src/network/` | 终端当前目录打开文件、SFTP 上传下载与取消、编辑保存和冲突、Git 差异和提交、端口转发启停逐条对照。单独验证 CodeMirror 替代方案，保持用途隔离，恢复时不自动启动转发 |
| 7C | `src/web/`、`src-tauri/src/infrastructure/web/` | 移除浏览器实现、命令与入口。不删除用户数据，旧布局仅显示可关闭的占位，不加载历史、代理和存储 |
| 7D | `src/server/services/`、`src/remoteRuntime/`、`src-tauri/src/infrastructure/remote_runtime/` | 通过原生客户端补齐远程文件、一次性下载、传输取消、Git 订阅、网络、配置、凭证和访问日志。多环境独立验证所有权、锁定、版本冲突和断开释放 |

旧桌面完成退役后，按入口引用清理 `src/remoteRuntime/desktop`、旧代理、React 远程服务封装和 Tauri 专属命令。先迁移行为测试再删除文件。官网和 Demo 若仍复用 React、xterm 或其他工作台模块，保留该部分依赖或单独打包，不可直接删除这些消费者使用的 `src/server` 模块。`src/web` 的浏览器面板实现已移除。

### P8 · 桌面发行切换（仅 M4）

- [x] 建立[独立候选流水线](../../../.github/workflows/gpui.yml)，不复用正式标签。Windows 实际验证 x64 ZIP，构建并反解 MSI，对照文件、安装范围和升级标识。隔离 Wine 环境演练升级、拒绝直接降级、卸载和回装。Linux x64 包实测解压、架构、动态库、XDG 入口、更新、卸载和回装。macOS 增加临时应用目录的换包、失败回退和卸载测试，仅在本机通过文件逻辑检查。
- [x] 为[候选打包工具](../../gpui-signing.md)提供独立签名选项。演练拒绝错误签名者、公证失败、时间戳警告和文件篡改。默认 CI 不签署发行身份，不上传公证。
- [ ] 在原生 Windows 干净环境实装 MSI，完成 macOS ARM64 与 Intel 两份候选包以及三平台的签名、权限、旧包回装验收。对照[当前发布流程](../../release.md)和[构建矩阵](../../../.github/workflows/build-desktop.yml)。
- [x] 在临时副本演练旧版数据读写器 → GPUI → 旧版数据读写器。正式切换前验证两个版本的配置目录互斥、原子保存和备份恢复。无法保证互斥时禁止并行写同一配置根。未经过单独评审不升级共享 schema。
- [x] 更新目录地图、架构、开发、部署和发行说明，保留兼容桌面和回退入口。核对原生桌面、纯 API 服务、官网与兼容工具各自的依赖图。
- [ ] 内测与选择性安装。跨平台验收、性能、签名和反馈通过后单独评审正式标签切换及清退过渡宿主。

**通过条件** 每个支持平台完成安装、升级、回退和代表性真实工作流，纯 API 服务、Demo 和正式配置兼容，7C 的功能取舍已明确。出现主机密钥处理偏差、数据丢失、会话串线、输入法不可用或启动失败即停止推广。

## 4. 验收与回退

### 性能与正确性

P0 先登记测试机和判定方法。两端使用 release 构建、相同字体、DPI、窗口、历史长度、日志种子与输入速率，区分冷启动和热启动。每组预热一次、正式至少五次，保留原始数据和中位数；逐帧和逐键记录 P95。进程树总资源与 GPU 占用分开报告，比较时包含 WebView 子进程。

| 场景 | 测量与建议门槛 |
| --- | --- |
| 启动、单窗静置 60 秒、20 个空闲会话 | 从进程启动到能接受第一个按键。记录 CPU、常驻内存、显存、唤醒次数。静置无持续无效重绘，单独标注光标闪烁 |
| 本地输入和中文 IME | 固定本地回显，测按键到对应画面呈现。若仅能测到提交则单列，不能代称端到端。60 Hz 设备初始目标 P95 ≤ 33.4 ms。SSH 网络延迟单列 |
| 100 MiB 有序日志、任意分片、快速滚动 | 记录输入字节数、解析吞吐、首尾序号、网格摘要、峰值积压。全部输入可核对，历史按设定淘汰，排空后队列回落 |
| 1/4/8 个可见面板、1080p 与 4K 150% | 同时输入和拖动，记录帧间隔、长帧占比、CPU/GPU。四分屏以 60 Hz 流畅交互为目标，八分屏定位饱和点。不以空闲帧率评价 |
| 100 次打开、换目标、移动、关闭及异常退出 | 错代事件零生效，子进程和监听资源无遗留。记录缓存稳定后的内存趋势，确保没有随循环持续增长 |
| Windows 真机、远程桌面、macOS 双架构、Linux 桌面 | 验证初始化失败、休眠恢复、跨屏缩放、输入法、复制和窗口控制。图形环境不兼容时保留旧版入口 |

**判定建议** 安全、会话隔离、输入顺序、输出完整性及配置兼容是硬条件。性能数字为规划目标，P0 后固定基准和误差范围。若同机关键指标比现版恶化超过 10% 且复测超出噪声，停止扩大试用并定位原因。至少在四分屏长帧占比、输入延迟或空闲资源中证明一项稳定收益，才建议扩大桌面替换范围。

### 远程端兼容矩阵

| 客户端与服务组合 | 必须通过的场景 |
| --- | --- |
| 现有 Tauri × S1 | 无首页、无静态资源，仍可登录、远程开终端、文件传输、查看工作区、锁定、接管与重连 |
| GPUI × S1 | 原生 HTTP/WS 客户端可解析 xterm 生成的快照，远程环境不启动 WebView 或本地代理 |
| 现有 Tauri × S2 | Rust 生成的 VT 快照可用 xterm 还原，鼠标模式、历史、目录、光标与后续输出正常 |
| GPUI × S2 | 无 Node 服务与原生客户端组合。离线查询应答一次，超过窗口的快照不死锁，异常掉线后仅当前 owner 可继续输入 |

**产物检查** 分别在干净构建机上执行服务与原生桌面 Cargo 构建，审查 `cargo tree -p qterm-server` 及 GPUI 应用的实际依赖、动态链接和包内资源。S2 镜像检查 Node 私有路径、环境变量和 JS 产物均不存在。在没有 Node 与前端资源的服务器上运行断线、恢复和传输集成测试。GPUI 默认包不加载 WebView、不需要 Node 或网页资源。CI 外部测试工具单独列出。

### 验证入口

测试与实现相邻。每阶段在 `docs/qb-spec/evidence/` 下按阶段保存提交号、命令、环境、脱敏截图或录屏、结果、未测项和回退演练记录。下列命令按改动范围执行，验证命令与平台差异见[复测说明](../evidence/QB-20261224-gpui-terminal/reproduce.md)。

| 变更 | 验证 |
| --- | --- |
| 旧版行为对照 | `pnpm exec vitest run src/terminal src/workspace`，Windows 追加 [ConPTY 实测](../../conpty-resize-testing.md) |
| 原生端 | 进入 `desktop-gpui/`，执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-targets --all-features --locked`，再做窗口与系统交互实测 |
| 共享核心、协议和传输 | `pnpm check:server`，按 [开发说明](../../DEVELOPMENT.md) 跑隔离 OpenSSH 集成测试。逐个检查受影响的 Cargo.lock |
| Tauri 宿主 | 进入 `src-tauri/`，执行 `cargo fmt --check`、`cargo clippy --all-targets --all-features -- -D warnings`、`cargo test --all-targets --all-features`。涉及原生依赖、Tauri 配置或打包时才加 `pnpm tauri build` |
| 仓库集成 | 每步 `pnpm check:source-size`，集成前 `pnpm check`。原有 `test:web` 与 `build:web` 已退役。兼容桌面保留远程接口测试，另用 `pnpm test:protocol` 和 API 集成验收。涉及 Demo 或官网跑 `pnpm test:demo` 和 `pnpm check:site` |

### 回退操作

- **S1 / S2 / R1** 保留上一稳定镜像摘要。S2 失败优先退到无网页的 S1 版本。必须退到更早镜像时先由反代只放行既有 API 和健康检查，禁止直连旧站点。镜像替换会结束内存会话，提前排空并通知用户，不能把容器重启当作网络断线。R1 失败可由旧桌面重新登录，按原确认流程接管。
- **P0–P2** 退出独立可执行程序，确认测试 PTY 已关闭，继续启动原版。回退实验依赖不会影响服务器工作区。
- **P3–P6** 预览版使用专用配置根和独立 locator，不能因为 release 编译就自动落到正式目录。使用测试账号和脱敏副本。发生问题先保存非敏感证据，再结束预览会话。共享核心改动独立提交，按兼容测试结果单独回退。
- **P7–P8** 暂停新包分发，提示用户保存工作并显式结束本地会话，退出新客户端后使用上一稳定版打开兼容数据。远程服务会话按原归属重连。若发生不兼容写入，保留现场副本并验证恢复点，不能直接覆盖新数据或盲目回滚凭证库。回退不承诺迁移活动 PTY。

## 5. 建议首批 PR 与排期

先拆出 S1 小版本。与桌面开发共用 PR 01 的回归样例，按以下服务端和客户端变更独立评审。

| PR | 交付 | 依赖 |
| --- | --- | --- |
| API-01 | 旧桌面无静态站点连接测试、只提供 API 的路由、镜像、CI、升级文档 | 01，合入后交付 S1 |
| API-02 | 离线双引擎快照往返与分片兼容报告 | 03 |
| API-03 | Rust 画面子进程、恢复与资源限制、旧桌面验收 | API-02 |
| API-04 | 纯 Rust 服务镜像、移除 JS worker 与私有 Node、兼容矩阵 | API-03、客户端远程验收 |
| 客户端远程 | 先提交登录、接管和锁定，再提交会话附着与流控，最后接入多环境工作区 | S1、P3，最后一步与 P5 集成 |

桌面主线仍按以下顺序推进。

| PR | 可评审的最小交付 | 依赖 |
| --- | --- | --- |
| 01 | 合成字节与尺寸夹具、xterm 逻辑快照、旧版测量记录 | 无 |
| 02 | 独立 GPUI 窗口、锁文件、尺寸检查和三平台编译任务 | 可与 01 并行 |
| 03 | 无窗口引擎、协议副作用隔离、与 01 的差异报告 | 01、02 |
| 04 | 固定网格绘制、字体与 DPI、IME 预编辑、命中测试 | 02、03 |
| 05 | 单个本地 PTY 双向数据流、退出、慢消费与取消 | 03、04 |
| 06 | ConPTY 缩放、真实 TUI、三平台 M1 演示与重估 | 05 |

**工作量分开估算。** 桌面本地终端 M1 约 3.5–6 人周，含直连 SSH 的 M2 约 7.5–12 人周。P0–P6 原主线为 10.5–18 人周，提前纳入 S1 和 R1 后，含服务器远程终端的 M3 合计约 13–23 人周。再计入 S2 的 Rust 画面迁移约 3–6 人周，合计约 16–29 人周。以上是可分工的工程投入，未计 M4，快照重建若需要新协议则在 API-02 后重估。

取消浏览器入口可以立即减少页面交付和浏览器兼容维护。彻底去除 Node 与 WebView 还需要重建画面恢复和远程交互，因此不能据此下调首版工作量。优先交付 S1，再根据 API-02 的实测结果安排 S2。
