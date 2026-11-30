# Architecture Spec

## Technology Baseline

- Desktop shell: Tauri 2
- Web server runtime: Axum + Tokio, authenticated HTTP/WebSocket, single-user container
- Frontend: React + TypeScript + Vite + xterm.js
- Core runtime: Rust + Tokio
- SSH: russh
- File transfer: russh-sftp
- Authentication: one-time password, reusable encrypted credential reference, and system SSH Agent

## Trust Boundaries

- 前端是不可信展示边界，只短暂持有输入或按需显示的单条密码；不得直接持久化。私钥正文、KEK、vault data key 永不进入前端。
- Tauri command 是 transport adapter，只校验 DTO、将敏感输入包装为 secret type、调用应用服务并映射错误。
- 应用层拥有连接、认证、host-key、终端和传输的编排与状态机。
- SSH/private-key/SFTP/known-hosts 是基础设施实现，不能把库类型泄漏为前端或持久化契约。

## Dependency Direction

```text
Frontend -> Desktop Tauri Commands / Web HTTP+WebSocket -> Application -> Domain / Ports <- Infrastructure
                                      ^                         |
                                      +------ composition ------+
```

`src-tauri/src/lib.rs` 是桌面组合根；`crates/qterm-server/src/main.rs` 与 `state.rs` 是 Web 服务组合根。共享 domain/application/ports 与非原生 infrastructure 位于 `crates/qterm-core`，共享传输 DTO 位于 `crates/qterm-protocol`。浏览器通过构建期 `@qterm/services` alias 选择 `src/server/services`，不模拟或暴露通用 Tauri invoke。Infrastructure 实现 ports；domain 和 application 不依赖 Tauri、russh、xterm.js 或具体存储格式。

开发桌面 flavor 由 `scripts/tauri.mjs`、macOS 专用的 `scripts/tauri-dev-runner.mjs`、`src-tauri/tauri.dev.conf.json` 与 `Info.dev.plist` 共同拥有：常规 `pnpm tauri dev` 自动合并 `Qterm Dev` / `com.qiubai.qterm.dev`；macOS 将热更新二进制原子放入 `target/tauri-dev/.../Qterm Dev.app` 后运行，使 LaunchServices 能读取唯一 identifier，Windows/Linux 继续使用 Tauri 默认 runner。其他 Tauri 子命令原样转发并继续使用 `tauri.conf.json` 的正式身份。开发配置不声明 `app.windows`，避免覆盖通用或平台窗口数组；组合根把主窗口标题同步为最终 productName。domain、application、IPC 与 React 不推断 flavor。

## Desktop Remote Runtime

Desktop aggregates workspace tabs from a persistent native local workbench and a bundled same-origin workbench document for each remote connection. Each document selects its own service graph through `src/remoteRuntime/services` and owns its authentication, sockets, revisions, drafts and workspace persistence. The host addresses tab commands by environment and workspace ID. Explicit disconnect flushes that environment, releases its access and removes its tabs. Remote processes remain server-owned.

The remote desktop never loads remote HTML into the trusted main WebView. A native Rust adapter owns the fixed upstream endpoint and its in-memory Cookie jar, exposes only `/api/v1/` through an ephemeral loopback listener, and validates a random path capability plus the main UI Origin. HTTP cookies and redirects are not passed back to the WebView. The existing server admission, lock, takeover and session-ownership checks still apply; native connections do not introduce a second privileged API or bypass server ownership.

## Frontend Styling and Theme Boundary

- `src/app/app.css` 是唯一顶层样式 manifest，只按固定顺序导入 application foundations、当前 theme 与 feature-local CSS；Workspace、Terminal、Files、Network 和 dialogs 各自拥有带前缀的规则。
- `document.documentElement[data-theme]` 是唯一 theme DOM owner，`src/app/theme/AppThemeProvider.tsx` 是运行期唯一状态 owner，只允许内置 `dark | light | cyberpunk`。Cyberpunk 是同步启动 fallback 与缺省值；React 首次渲染前从 Settings snapshot 引导已保存选择，不支持 system/auto/custom theme。Tauri native window 只接收 light/dark，Cyberpunk 由 window adapter 显式映射为 Dark。
- `src/app/styles/themes/{dark,light,cyberpunk}.css` 实现共享 surface/text/border/status、完整 terminal ANSI、editor 与 workbench component semantic token contract。`--signature` 表达主题识别，`--primary-action` 表达主要动作，`--navigation-accent` 表达应用级导航选中强调，`--selection-surface/--selection-marker` 分别表达内容选中底与边界/标记，`--workspace-tab-active-text` 表达顶部当前工作区文字。三套 preset 的活动 Block 标题都必须使用自身强调色的克制渐变，并与活动边框形成同一层级；Workspace 属于应用级导航，当前项使用 accent surface/轮廓/图标与 `text-strong` 文字，不得把 Cyberpunk 的黄色内容 selection marker 混入青色 Workspace 容器。Cyberpunk 的 Settings、连接目标、凭证、文件、页签与 segmented control 内容选中态继续使用黄色轻量 surface 和亮黄标记，未选中功能图标、连接、启用、焦点、浮层边界和滚动反馈使用青色；Files 是局部强调例外，文件行 hover/focus、对应图标、CodeMirror 当前行/行号与编辑光标使用活动 Block 边框同源的低强度亮黄 active surface/marker，但键盘 focus outline 仍为青色。文件列表 selected 行使用同源亮黄一像素内框、轻量黄色 surface 与活动 host 同源红色文本，文件图标和选择标记仍为亮黄；CodeMirror 文本选区使用独立的中强度透明黄 surface 与柔和高明度赛博红文字，保留黄底红字但不得让两个高饱和色处于相近亮度，合成后的文字对比度至少为 4.5:1。CodeMirror 存在非空选区时必须通过 state-derived editor attribute 暂停内容区 current-line surface，保留行号和光标定位反馈，避免半透明选区与当前行底叠加产生局部色差。chrome、utility rail 与 workspace 画布不得用无状态意义的黄色渐变。warning 使用琥珀；除上述 Files selected 文本和活动 host 的主题化强调外，danger 只用于失败、删除、不可逆确认及关闭控件的 hover/pressed，不用于普通选中或装饰。跨主题的文字强调/禁用层级、图标、control hover、Block 边界/header、scrollbar，以及 manager sidebar/editor、card、popover/menu 的 surface 与交互状态，必须由 feature CSS 直接消费语义角色，不得由某一主题的 selector 修补；Light 与 Cyberpunk 常规小字角色在基础 surface 上至少保持 4.5:1。遗留 feature 原始暗色值由仅在 Light root 生效的 `lightOverrides.css` 兼容层隔离，新增 feature CSS 受 raw-color budget 测试约束，后续应继续按功能语义收敛而不是扩大兼容层。
- 文件、编辑器、终端、网络与连接 context menu 共享 `menu text / secondary / disabled / hover` 主题角色。禁用菜单项必须用校准后的实色文字并覆盖全局 button opacity，背景保持透明，图标和快捷键继承同一禁用色；任何 hover/focus 高亮都只能命中 enabled item。Light 兼容层不得重新接管菜单按钮颜色。
- `src/components/Button.tsx` 与 `button.css` 共同拥有文本操作按钮、图标按钮和非交互状态标签的共享视觉与可访问契约。Button variant 表达动作语义、size 表达密度；feature 只追加布局类并继续拥有业务事件。tabs、menu item、选择卡片、列表行和 disclosure control 不得为复用外观而包装成 Button。旧按钮类只允许作为迁移兼容别名，不得再建立独立色板或 Light 主题修补。
- xterm 通过 `src/terminal/terminalTheme.ts` 从 CSS semantic tokens 生成 palette，并以 registry 刷新全部存活实例；CodeMirror 由 Files feature CSS 消费 editor tokens。原生窗口主题只能通过 `src/lib/tauri/window.ts` 的窄 adapter 协调，非关键 native 同步失败不得阻塞 WebView 主题或启动。
- `WorkspaceProvider` 保持唯一 Context 门面与异步编排权威；runtime 默认值、epoch/failure key、connection intent 和 route notice 等无 React 规则由 `workspaceRuntime.ts` 拥有，不建立第二份运行时状态。

## Model Separation

- Domain model 表达 profile、authentication request、trust decision、session 和 transfer 状态。
- 普通 IPC DTO 只包含 UI 所需字段和稳定错误码；认证请求 DTO 是唯一允许短暂携带密码/口令的受控例外，且不得被记录或持久化。
- Persistence model 带 schema version，只接受当前开发 schema，不直接复用 domain struct；不兼容文件默认显式拒绝且不得自动改写。设备安全设置是开发期例外：旧 `settings.json` schema 可直接删除并采用当前默认值，未来版本与损坏的当前版本仍保留并报错。
- russh/lib types 只能存在于 infrastructure 和组合根附近。
- Authentication 使用有限策略边界；一次性 password、stored credential 和 SSH Agent 由 session 请求表达，平台 Agent 协议只存在于 infrastructure adapter。`manual` 只属于 profile 连接策略，不是 session auth variant。
- profile-auth resolver 把 SSH Agent 或 `credentialId` 解析为无秘密 IPC 请求，并让 `manual` 返回人工认证流程。session command 在 Rust 内通过 credential application service 得到 `AuthRequest`；WorkspaceProvider 和 WebView 不读取私钥或批量凭证。
- profile route resolver 只接收目标 profile ID，在 Rust 内把 `jumpProfileIds` 显式数组解析为跃点到目标的有序路径。被选 profile 作为跃点时只贡献自身端点和认证，不递归展开它自己的目标路径。domain 统一校验引用存在、自引用、重复、最多 4 个中间节点及中间节点认证资格；候选查询与保存使用同一规则，WebView 不提交 endpoint、认证材料或运行时 route。
- credential application service 拥有凭证实体、保险库生命周期与恢复重置用例；`CredentialVault` port 提供恢复材料准备、初始化、解锁、锁定、主密码重包、恢复轮换、列表元数据、密码/私钥存取和整体 clear。Json adapter 实现 envelope encryption、严格恢复文件格式与 zeroized runtime data key；Tauri command 只拥有系统文件选择、受限文件 I/O，以及对 Rust SSH infrastructure 密钥生成能力的窄化编排。
- settings domain/application 拥有两项可选自动锁定时长、Qterm 配置根规则、封闭的设备外观偏好与启动更新检测偏好。组合根根据 Rust `debug_assertions` 在启动前选择互不 fallback 的 locator/default-root：Development 为 `~/.qterm-location.dev.json` 与 `~/.qterm-dev`，Production 为 `~/.qterm-location.json` 与 `~/.qterm`；随后从所选根派生 `data/`、`device/` 与 `cache/` 并把具体文件路径注入全部 repositories。build mode 与 home 下物理命名不进入 domain、command 或 React；settings snapshot 只投影当前模式的非敏感默认根供恢复默认。外观在独立的 `device/appearance.json` v4 保存主题、10–32 px 的终端字号，以及各自独立的 10–20 px 文件管理和 Git 字号。读取 v1–v3 时沿用已保存的主题和字号，缺少的终端字号默认为 13 px，文件管理和 Git 字号各默认为 11 px，首次保存时升级；更新偏好使用独立 `device/updates.json` schema v1，只保存是否启动检测；二者都不与 `device/settings.json` security schema 共用 record，缺失或读取失败使用安全默认，损坏/未来文件不得覆盖。系统设置 command 只提供窄更新 API；配置根保存只初始化目标分区并更新当前模式 locator，运行时仓库在重启前不切换。更新网络请求、SemVer 比较和短暂提示由 frontend update adapter 与 Workspace shell 编排，不进入 settings domain。credential lifecycle application/runtime coordinator 拥有最近解锁时间、凭证固定有效期 deadline 与统一 lock；React timer、window blur 和 command handler 不拥有凭证有效期规则。
- WorkspaceShell 通过 `useTerminalAutoLock` 编排终端空闲锁：从设备设置读取可选时长，以绝对最后活动时间和可清理 timer 监听键盘、指针按下与滚轮输入，并在页面恢复可见或窗口获得焦点时重新检查 deadline。终端输出、网络活动与重绘不续期；到期复用统一终端锁入口：桌面端执行 vault lock 与挂载期锁屏，Web 端执行服务端 terminal-lock API。
- 连接 profile catalog 同时保存独立的一层 `ProfileGroup` 与 profile 的可空 `groupId`。domain 不提供父分组字段；repository 在单次锁定和原子写入内维护引用完整性，删除 group 时清空相关 profile 引用而不删除 profile。
- `connections.json` schema v6 持久化顶层 `groups`、profile `groupId`、`manual | password | privateKey | sshAgent` 偏好、可空 `credentialId` 与有序 `jumpProfileIds`，不保存私钥路径。reader 在载入与写入时验证全部显式路径；被引用的跃点不可删除，使既有依赖路径失效的修改不可保存。`network-forwards.json` 使用独立 schema，按 `profileId` 保存非敏感 Local/Remote/SOCKS5 规则，不保存运行状态；它与 connections/vault 同处当前配置根的 `data/`。profile、network、vault 和 workspace reader 只接受当前 schema，旧版本不运行时迁移。
- 不兼容连接配置的破坏性清理由 application 协调 profile 与 network repository：profile repository 在删除瞬间再次确认 `connections.json` 确为 unsupported schema，随后清除 `connections.json` 与 `network-forwards.json` 并关闭 Network session。command 不接受路径或 force 参数；凭证和 Workspace 不参与清除。
- profile 删除由 application use case 协调 ProfileService 与 NetworkService：先校验两侧存储可读，再删除 profile 并按 profile 在单次 Network repository 写入中批量删除规则；第二步失败时尽力恢复 profile。成功后 command 只负责关闭对应 Network session 并返回删除摘要。React 不逐条编排跨 repository 删除，credential 永远不在该流程中删除。
- SSH Config 导入先由前端紧凑说明窗取得用户明确意图，再由 command 通过默认定位 `~/.ssh` 的系统选择器取得授权文件，并只向 WebView 返回一次性预览令牌与文件名；config 路径留在 Rust 内存。infrastructure 适配器负责所选入口的有界读取、相对 Include 展开和 Match 隔离，解析器模型不得跨越 infrastructure 边界。WebView 只以预览令牌、候选别名、私钥索引和可选口令提交选择，不能接收或提交 groupId、配置路径、私钥路径或私钥正文；command 固定把导入 profile 的 groupId 设为 null。提交重新解析授权文件；批量导入先校验全部候选，再原子写入 profile，失败时回滚本批次新建凭证。私钥复用比较解析后的公钥身份，不比较凭证显示名称。
- SSH Config 的 opaque preview ID 替换/过期、重复候选判断、唯一命名和 profile input 映射由 application `SshConfigImportSession` 拥有；恢复重置与私钥草稿 pending 生命周期由 application `CredentialWorkflowState` 拥有。commands 继续负责系统对话框、DTO、错误映射、实际凭证/profile 协调与失败回滚。

## Workspace UI Model

- 长期界面层级固定为 `Workspace → Block layout`。顶部每个标签直接对应 Workspace，不存在下拉 Workspace 管理器或内部终端 Tab。当前 Block 实现 Terminal、Files 与 Network，未来 Web/AI 等类型必须通过显式 widget 边界加入。
- Workspace 直接拥有可序列化 layout tree 与 active block；Terminal、Files 与 Network Block 都以稳定 block id 隔离运行时。Terminal 持有本地 PTY 或交互 SSH session，Files 只持有本机来源或独立 SFTP SSH session，Network 持有独立 SSH session、listener、活动转发与子 channel；Network 运行状态不进入 Workspace reducer。
- 切换 Workspace 只改变可见性和焦点，不关闭、重建或混用活动 session。显式关闭 Block 才触发对应 session close；关闭 Workspace 必须级联处理其 Block。
- 高频终端字节直接进入 block-scoped xterm runtime，不进入 Workspace reducer 或持久化 model。
- Workspace、layout、Terminal/Files/Network 的 profile 引用与文件路径可以持久化；Network 规则由独立 repository 按 profile 保存。session id、listener、活动转发、终端 buffer 和私钥口令禁止持久化。用户明确保存的密码只能进入独立加密 vault，不得进入 Workspace/profile/network rule。
- 前端组合入口只装配 workspace shell。layout tree 变换、terminal runtime registry、工具弹窗和持久化 IPC 必须拥有独立模块边界。
- ConnectionDialog 只编排 profile/group CRUD 与管理器内部编辑状态；浏览、编辑、保存和复制 profile 不得调用 Workspace 的 Terminal/Files/Network target selection 或 session connection API。Block header 的目标选择器拥有目标切换与连接发起职责。
- `useTerminalLock` 拥有终端锁展示与恢复编排，`useTerminalAutoLock` 拥有当前页面最后活动时间：锁屏挂载在 `workspace-stage`，只有工作区内容必须 inert 且隐藏于辅助技术；顶部 `app-chrome` 位于锁定边界外，Workspace 切换/新建与窗口控制保持可用。Escape、背景点击和终端操作快捷键不得绕过锁屏；专用锁屏只短暂持有主密码输入；桌面端复用 credential unlock IPC，Web 端调用会验证主密码的专用终端解锁端点。settings 只保存空闲策略，当前锁定状态和活动时间不得进入 Workspace reducer 或 persistence。
- SSH session 必须带显式用途。`Terminal` 用途可以申请 PTY/shell并接受 write/resize；`Files` 用途不得申请 PTY/shell，只接受 SFTP 目录和传输控制；`Network` 用途不得申请 PTY/shell/SFTP，只接受有界的 TCP forwarding start/stop/close 控制。
- 三类 SSH session 都从目标 profile ID 解析同一 route。首节点使用常规 TCP SSH，后续节点在前一 handle 上打开 `direct-tcpip` channel 并以 `russh::client::connect_stream` 建连；每个节点独立完成 host-key 与认证。上游 handle 由该 session 独占并在失败、取消或关闭时全部断开，不跨 Block 池化或共享。
- 远程 Files leaf 初次创建或切换 profile 时必须自动请求自身的 SFTP 会话，不复用来源终端 session；本机 Files leaf 不触发认证。
- Network rule 字节只在 Rust TCP socket 与 SSH channel 之间流动，不进入 WebView。一个 Network Block 内的活动规则共享该 Block 的 Network session；不同 Block 和 Terminal/Files runtime 不共享生命周期。规则默认停止，切换 profile 或关闭 Block/Workspace 必须级联取消 listener、remote forward、子 channel 与 session。

## Streaming Rules

- 高频、有序终端输出和传输进度使用 Tauri IPC Channel。
- 内部队列必须有界；小输出可批量后发送。
- 所有长任务必须拥有取消路径、超时策略和幂等 close。
- 大文件必须流式处理，禁止为方便一次性读入内存。

## Security Rules

- 私钥只能通过凭证管理中的系统文件选择器、SSH Config 预览中的逐项明确授权导入，或由 Rust SSH infrastructure 使用系统 CSPRNG 生成；设备路径、生成种子和私钥正文不进入连接配置或 WebView。
- SSH Agent 私钥不得由应用读取或导出；Unix 仅通过 `SSH_AUTH_SOCK`，Windows 通过 OpenSSH Agent named pipe 或 Pageant 请求签名。
- profile 只允许保存认证偏好和 `credentialId`。`secrets.vault` 使用 Argon2id KEK 与独立 256-bit recovery key 分别包装同一个随机 data key，并用 AES-256-GCM 逐条加密密码、私钥正文和可选口令；恢复文件只保存 vault identity、generation 与 recovery key，不保存主密码、data key 或凭证明文。主密码、KEK、recovery key 和 data key 禁止进入 WebView 或日志。
- 密码和口令使用 secret wrapper，在成功、失败、取消和断开路径释放；不得通过 Debug/Display/Serialize 泄漏。
- 私钥正文只存在于 Rust Core 的导入、生成、认证与公钥派生路径，不得进入前端、日志或应用配置文件。SSH infrastructure 按容器识别 OpenSSH、PKCS#8 与 PuTTY PPK v2/v3 加密私钥、在解密前限制 PPK Argon2 资源参数并归一稳定失败，不依赖外部本地工具。导入支持 Ed25519、ECDSA P-256/P-384/P-521 与 RSA。RSA 认证只使用 RSA-SHA2-512/256。生成只开放 Ed25519 与 ECDSA P-256/P-384/P-521，并在 Rust 内序列化后直接交给既有加密 vault；公钥派生复用同一私钥解析器，窄化 credential IPC 只接收凭证 ID 并只返回标准 OpenSSH 公钥文本。
- host-key unknown 需要用户明确接受；changed 必须阻断。
- 多跳 route 的 host-key、认证与隧道错误必须携带结构化节点元数据和阶段；未知密钥的待确认状态必须先在 Rust 注册，再向 WebView 发事件，避免即时确认竞态。非最终节点不得接受服务器发起的 remote-forward channel。
- 敏感值仅允许进入一次性认证或窄化 vault IPC DTO；凭证摘要列表只返回 ID、名称、类型和算法元数据，并允许在 vault 锁定时读取，以保持 profile 引用可解释。读取密码、私钥正文及凭证库写操作仍由后端要求解锁；连接编辑器更改 profile 的凭证引用前由前端先完成解锁交互。前端只有在凭证管理中由用户明确点击“显示”后才可恢复当前选中的单条密码，私钥内容没有返回 IPC。任何敏感值都禁止进入日志和 panic message。
- 整体 clear 删除 `secrets.vault` 和内存派生密钥并解除 profile 引用，同时保持 profile/workspace 实体不变；存储删除失败时必须保留运行时状态并返回稳定错误，不得伪报成功。
- 主密码变更必须在后端验证旧密码，使用新 salt/KDF 重新包装同一个随机 data key 并原子写回；不得把 data key 或逐条凭证明文送入 WebView。凭证库有效期届满只锁定 runtime key，不删除凭证或终止既有 SSH/SFTP 会话。
- 手动或空闲触发的“锁定终端和凭证”必须先完成后端 vault lock 再进入前端锁屏；主密码验证成功后通过既有 vault unlock 同时恢复两者并重新开始空闲计时。桌面终端锁阻断工作台展示与交互；Web 终端锁同时暂停业务 HTTP 与数据 WebSocket，服务端拒绝锁定期间的数据访问，后台会话继续运行。状态不写入配置文件，也不宣称为 OS 级安全边界。Web 登录会话的 terminal_locked 字段是锁状态权威来源；刷新恢复的 owner 轮换保留该字段，新的登录/接管及撤销结束旧锁生命周期；接管时在 vault_gate 内读取凭证库状态，若已初始化且非旧版，在同一 Access 临界区创建新 owner 及其锁定标记。新页面验证主密码前不得读取业务数据或附着后台会话，resume 不解除该锁。读状态、锁定和解锁端点复用 vault_gate 与当前 owner 校验，专用解锁在验证主密码后才清除锁标记；仅解锁凭证库不解除终端锁。Web 首屏处于 checking 状态，锁定或未知时工作区必须同时隐藏、inert 且 aria-hidden，失败允许重试，迟到响应不得解除较新的锁。
- 初始化与恢复轮换的每个系统文件选择器之前都必须显示明确的前端确认；用户取消属于正常中止，不映射为错误。恢复重置拆为选择验证旧密钥与保存提交新密钥两个 IPC 阶段：准备 IPC 必须先完整校验恢复文件格式、vault ID、generation 与 AEAD 包装，成功前前端不得显示或收集新主密码；验证成功后前端才显示新密码表单，随后显示“保存新恢复密钥”，用户再次点击后才能打开保存窗口。阶段间当前/替代恢复材料只以 zeroizing 类型暂存在 Rust `CredentialState`，返回、关闭或取消时由清理 IPC 删除，路径与内容不得进入 WebView。恢复文件只在用户选定保存目标后写入，默认文件名为 `qterm-recovery-{Unix 时间戳}.key`。恢复重置使用新主密码重新包装原 data key，并生成下一代恢复文件使旧文件失效；替代恢复文件保存取消或失败时不得修改 vault。旧版 vault 不迁移，只允许经现有破坏性确认流程定向清除 vault 与 credential references。
- Tauri capabilities 使用最小权限；前端不能直接执行任意 shell 或读取任意文件。
- 安全关键行为必须由真实 sshd/SFTP、密码与私钥 fixture 集成测试保护。

## Web Runtime Boundary

- Web 访问密码、主密码、恢复密钥与导入私钥口令分别使用全实例内存滑动窗口，连续 60 秒最多放行 5 次，主密码的解锁与变更入口共用预算。超限在验证前拒绝，返回与凭证错误一致的公开响应，内部日志保留限流原因。失败响应使用共同时间目标及随机抖动，等待必须在业务锁释放后进行，并以独立并发上限约束等待请求；该机制降低时序差异，不保证恒时。预算不随页面或 owner 轮换清空，服务重启清空。

- 登录与 vault 解锁独立；服务要求显式 origin（二进制默认 HTTPS 或回环 HTTP；Compose 默认通过 QTERM_ALLOW_INSECURE_HTTP=true 允许远程 HTTP）、Argon2id 密码哈希、HttpOnly Cookie、mutation/WS Origin 验证和会话所有权检查。单实例新登录撤销旧登录、锁定凭证库，但保留后台会话；数据目录具有进程独占锁。
- 会话由服务端注册表按稳定 Block ID 持有，与 WebSocket 视图生命周期分离；headless xterm 子进程维护屏幕/滚动历史并回答终端查询。接入在同一锁下读取屏幕和订阅后续输出；慢客户端重新接入最新屏幕，不重放输入。整个工作台由服务端 Access 注册表授予单页面独占访问，密码验证只检查占用，明确确认后原子接管；Cookie、页面恢复凭证和文档身份共同校验 HTTP/WS。在线心跳与断线宽限支持刷新恢复；撤销通知使旧页面停止重连，不提供只读模式。工作区权威快照和文件草稿留在服务内存，版本号防止旧页面覆盖。明确关闭和服务退出才结束进程；服务重启不能恢复内存运行状态。
- HTTP 文件传输使用限定大小的临时文件、所有者绑定的取消标记及一次性短期下载票据。启动只清理独立传输缓存。
- Web 直接复用桌面 WorkspaceShell、管理弹窗和主题；本地 PTY 和本地文件运行于服务账户/容器内部，受相同登录、Origin 和会话生命周期约束。Git/network DTO 由 qterm-protocol 共用，服务端显式路由委托核心 GitService/NetworkService；Git/Network SSH 按稳定 Block ID 保留，网络运行标记由服务端提供，本地/远端转发与 SOCKS5 端点位于服务主机/容器或 SSH 远端。文件适配器负责浏览器选择/拖放与目录 tar 下载。系统 Agent、浏览器 Block 尚未接入 Web（浏览器按需求暂缓）；具体范围、部署和验证入口见 `docs/server-runtime.md`。

- 浏览器恢复文件由显式下载加独立保存确认完成；浏览器选择的私钥/恢复文件通过受限上传交给 Rust，生成的私钥、解密数据密钥仍不返回浏览器。这是 Web 文件接口的必要边界，桌面端继续使用原生文件选择器。

- Web 的 `ServerWorkbench` 在锁状态确认且已解锁后才首次挂载 WorkspaceProvider、面板与会话恢复；后续锁定保留组件状态和未保存草稿，但隐藏工作台及其 portal，暂停轮询、目录读取、草稿同步和通知。`dataAccess` 拥有可撤销的请求信号，锁定中止 HTTP/XHR 并拒绝迟到结果；`sessionTransport` 断开视图而不删除后台会话，解锁仅重新附着原 session ID，不重放输入或认证信息。
- 服务端 `data_access` 在登录校验后按 HTTP 方法和精确路径放行最小控制接口：auth、access presence、terminal-lock 状态/锁定/解锁和 logout。业务接口返回独立的 423/terminalLocked，不触发登录过期。请求体、响应体与数据 WebSocket 使用可撤销访问代次，锁定/解锁后旧流仍失效。锁定取消文件传输并清除未领取下载票据；已接受的普通 mutation 不回滚或自动重放，解锁后重新同步状态和持久化 revision。已发送的字节及锁前浏览器历史无法撤回。


### Web 凭证与 Git 观察通道

`ObservedVault` 在真实生命周期状态变化后发布独立 watch revision；`access_socket` 在工作台未锁定时发送基础状态，禁止复用 Access 撤销代次，避免仅锁凭证库关闭现有终端。前端 observer 区分首次基线与后续变化，过滤迟到 HTTP 和旧 revision，重新连接时接受新的服务端基线。

Git 使用独立、受 data permit 约束的 `/git/events`，不混入终端输出。`Observations` 按 owner + target 共享短期快照与采样任务，WS 只传失效通知，HTTP 读取缓存；缓存不持久化。Local 使用 native 文件监听（含 `.git` 指针和 commondir）、350ms 合并及低频校准，Remote 使用按订阅存活的 15 秒共享采样。应用内 mutation 的快照立即进入缓存，慢采样不能覆盖较新的 mutation 结果。最后一个订阅 drop 终止任务；锁定撤销 WS/HTTP，解锁重新建立订阅和基线。
