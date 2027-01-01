# Qterm Server 远程 API

Qterm Server 是单用户 Rust 服务。`GET /healthz` 返回 `ok`，其余业务通过 `/api/v2/` 下的 HTTP 和 WebSocket 访问。`/`、`/index.html`、静态资源和未知路由都返回 404。服务不包含浏览器工作台、图形库、Node 或前端构建产物。

## 从 Desktop 连接

在 [GPUI 桌面](../desktop-gpui/README.md) 选择「服务环境 → 连接服务器…」，输入与 `QTERM_PUBLIC_ORIGIN` 匹配的协议、主机和端口，如 `https://terminal.example.com`。不要附加 `/api/v2` 或子路径。访问根路径看见 404 属于预期行为，部署探针请改用 `/healthz`。

GPUI 直接连接每个服务，分别持有客户端 ID、访问凭据、内存 Cookie 和取消范围。服务地址不能带用户信息、查询参数或片段。客户端拒绝重定向。桌面端和服务端必须同时升级到 V2。代理需转发 `/api/v2/` 下的 HTTP 和 WebSocket，不提供旧版通信接口。已保存的服务地址、连接配置、凭证和主机信任沿用原有格式。

### 连接初始化

1. 登录、接管或恢复访问后，桌面端在 `/api/v2/access` 控制通道首帧中发送访问证明、`version: 2` 和能力列表。双方均校验 `bootstrap`、`ackBytes`、`draftSplice`、`bootstrapDelta`、`eventStream`、`directAttach`、`draftManifest`、`writeReceipts` 和 `configSync`，允许额外能力。早期 V2 客户端与服务端需一起升级。`ready` 帧返回 `protocolVersion: 2`、`runtime: "qterm-server"`、能力列表、进程标识 `instanceId` 和工作区锁定状态 `locked`，登录时无需再分别查询认证与锁定状态。
2. 未锁定时，桌面端发起一次 `GET /api/v2/bootstrap`，获取工作区及版本、连接列表、后台会话、当前环境设置、草稿元数据和进程标识。服务端用同一份会话清单恢复遗漏的布局节点，再返回工作区。锁定时禁止读取。桌面端拒绝与控制通道实例不一致的响应。
3. 控制通道掉线时停止业务请求，按 1、2、4、8、15 秒的间隔重试，之后保持 15 秒基准，各次额外随机延后最多 20%。服务重启后需重新登录，旧内存会话不会自动重建。

### 配置同步

桌面在「系统设置 → 通用」发起一次单向同步。同步使用 HTTPS，开发环境允许回环 HTTP。即使服务端允许普通 HTTP 登录，也不会在普通网络 HTTP 上传输同步数据。反向代理需要允许同步请求体，预览和提交的上限为 24 MiB。

所有同步请求均为 `POST /api/v2/config-sync/` 下的受保护请求。每个环境同一时间只保留一个待确认授权。

1. 桌面在本机验证本机主密码。`authorize` 独立验证当前服务端连接密码和服务端主密码，返回一次操作 ID 及所选范围的元数据清单。网络规则需要连接和分组元数据来解析引用。服务端不会收到本机主密码，两个凭证库原有的解锁状态保持不变。
2. 桌面计算差异并显示预览。确认后 `preview` 绑定此次上传变更或下载凭证 ID，`commit` 一次性消费授权并传输所需的加密凭证。下载时由桌面提交本机事务，上传时由服务端提交事务。授权最长 5 分钟，取消、断开、锁定或接管后不能继续使用。
3. `cancel` 撤销未提交的授权。`result` 可查询最近 16 笔上传回执。提交结果不明确时，桌面通过回执核对，不会自动重发凭证。

`data/config-sync.json` 保存同步元数据，与连接、网络规则和凭证库共同参与目标端的回滚事务。桌面按服务来源和两端的凭证库标识隔离映射，记录两端 ID 和上次确认的版本。重启服务不会改变映射，重建凭证库或更换来源后需要重新匹配。现有目录合并和备份不迁移同步记录。

### 增量初始化与保存

首次初始化返回 `instanceId`、`revisions` 和 `workspace`、`profiles`、`settings`、`sessions`、`drafts` 五个模块。`revisions` 中的值是各模块快照的不透明标识，与工作区保存时使用的数字版本号分开维护。重复请求通过 `X-Qterm-Revisions` 请求头发送只含 `instanceId` 与 `revisions` 的紧凑 JSON。没有本地缓存的模块不发送标识。服务端对照实际快照，只省略当前实例中标识匹配的模块。缺少版本信息或实例不同会返回完整响应。空集合代表清空，省略字段代表复用。

缓存仅属于当前客户端，保存在内存中。锁定时停止数据通道，解锁后重新校验模块标识。退出、接管或凭据过期后释放缓存。`drafts` 按窗格键记录 `draftId`、`revision`、`size`、`dirty` 和 `cleared`，不包含文件正文。不存在、已清空或已确认内容与清单匹配时，桌面端跳过草稿读取请求。

`PUT /api/v2/workspace` 和 `PUT /api/v2/runtime/panes/{key}` 必须携带 UUID 格式的 `operationId`。同一访问所有者对同一资源使用相同操作 ID 和请求内容重试时，服务端先查回执并返回首次结果。内容不同返回 409 和 `operationMismatch`。回执仅保存在进程内，最多 512 条，有效期 10 分钟。丢失响应时客户端在原访问期间最多重发一次保存请求，回执过期后仍由版本校验保护。其余写入和终端按键不套用此策略。

### 共享事件

每个环境通过 `GET /api/v2/events` 升级到一条独立的 WebSocket，首帧携带协议版本和访问证明。事件与终端使用独立的连接配额。`subscribe` 订阅 Git 目标，`watchTransfer` 订阅传输任务，`unsubscribe` 按订阅 ID 释放。服务端发送 `repositoryChanged`、`transferProgress`、`catalogChanged` 和 `subscriptionError`。目录变更计数用于提示连接配置、设置或会话集合的变化，实际数据由初始化接口提供。

同一 Git 目标共享订阅及当前版本的快照请求，最后一位观察者离开时取消。服务端每 250 毫秒合并传输进度，只推送变化的值。上传和下载的完成状态以 HTTP 结果为准。事件通道短暂中断时，桌面端按当前订阅集合重新订阅。锁定后取消整组订阅，控制通道继续独立工作。

**环境边界** 在服务器环境中，「本地终端」和「本地文件」属于服务账户。原生部署指服务器主机，Docker 部署指容器。服务器发起的 SSH 也使用该环境的连接配置、凭证和主机信任。切换环境不会把操作转给本机同名连接。

## 容器启动

基础 `compose.yaml` 从 GHCR 拉取 Linux AMD64 镜像，默认使用 `ghcr.io/qiubai-lab/qterm:latest`。版本发布流程同时更新 `:vX.Y.Z` 和 `:latest`。开发测试可设置 `QTERM_IMAGE=ghcr.io/qiubai-lab/qterm:main`，跟随 `main` 上通过服务端检查和容器验收的提交。完整的准备、权限、源码构建、升级回滚与备份步骤见 [本地容器部署](container-deployment.md)。

```sh
cp .env.example .env
mkdir -p ./data
mkdir -p .server-secrets
chmod 700 .server-secrets
vi .server-secrets/password
# 填入一行 12–1024 字节明文密码，或完整 Argon2id PHC 哈希。
chmod 600 .server-secrets/password
docker compose pull qterm
docker compose up -d --no-build --wait --wait-timeout 90
```

密码文件允许末尾换行，明文两端空格保留。服务启动时将明文转为内存中的随机盐哈希，原文件不变。容器基于 Ubuntu 24.04 LTS，默认以 root 运行，因此示例使用文件 `600`、父目录 `700`；切换服务 UID 后需调整密码文件读取权限。已有哈希文件可在 `.env` 设置 `QTERM_PASSWORD_SOURCE_FILE=./.server-secrets/password.hash`。在使用初始密码时，修改密码文件后重新创建容器生效。

默认 Compose 使用 `network_mode: host`，监听宿主机 `0.0.0.0:8080`，并传入 `QTERM_ALLOW_INSECURE_HTTP=true`。`QTERM_BIND_HOST` / `QTERM_PORT` 控制服务实际监听地址，健康检查同步跟随；不再配置 Docker `ports`。默认服务地址为 `http://localhost:8080`，内网直连时将 `QTERM_PUBLIC_ORIGIN` 改为真实的 `http://服务器IP:端口`。访问地址必须与该 origin 完全一致。

两种完整部署方式见 [内网 IP 直连 HTTP](container-deployment.md#案例一内网-ip-直连-http) 和 [域名 HTTPS 与同机 Nginx](container-deployment.md#案例二域名-https-与同机-nginx)。HTTPS 场景将 Qterm 绑定到 `127.0.0.1`、关闭 HTTP origin 许可，由代理加载证书并转发 WebSocket Upgrade、Origin；设置 HTTPS origin 本身不会启用服务端 TLS。直接运行二进制或 `docker run` 时，HTTP 许可开关仍默认关闭，需要自行传入。源码构建使用 `docker compose -f compose.yaml -f compose.build.yaml up -d --build --wait`。

## 首次使用

1. 在桌面客户端使用部署时设置的服务密码登录。已经有客户端在线时可以取消或明确接管。取消不会中断原客户端。
2. 已初始化凭证库的服务会要求输入主密码。首次设置时通过「凭证」保存独立恢复文件并确认，再设置主密码。服务登录密码与凭证库主密码独立。
3. 用「连接」管理配置、分组和跳板。核对每一跳的指纹。连接服务器本机终端、SSH 或文件面板前先确认当前服务地址。
4. 在「服务环境」里切换环境、查看日志记录或断开。主动关闭远程面板会请求结束所属会话。网络中断、锁定、注销与接管会撤销访问，保留允许续接的会话和已同步草稿。仅在同一个服务进程存活期间可续接。

桌面与服务端都升级后，可在登录时开启「信任此设备 24 小时」。服务端须已设置主密码。HTTP 和 HTTPS 都支持此功能，HTTP 仅限可信网络。断开连接后，选中同一服务器只需输入主密码。要立即取消信任，在「服务环境」选择「退出登录并取消设备信任」。

## 修改与重置连接密码

### 在线修改

升级桌面和服务端后，连接服务器并解锁工作台，在「服务环境 → 修改连接密码…」操作。入口位于「日志记录」上方，仅对支持 `changeLoginPassword` 的当前服务器显示。使用 HTTPS 或本机回环地址。远程明文 HTTP 即使允许登录，也不能在线改密。

1. 核对弹窗中的服务器地址。没有服务端主密码时，先在「凭证」中初始化服务端凭证库，并妥善保存恢复文件。
2. 输入当前连接密码和**服务端**主密码。即使设备受信任或凭证库已经解锁，仍须重新输入这两项。本机主密码不参与验证。
3. 输入并确认新连接密码。使用单行 12–1024 个 UTF-8 字节，首尾空格会保留，不能与当前连接密码或主密码相同。
4. 成功后当前工作区和终端保持在线，凭证库的锁定状态不变。服务端立即撤销设备信任、待接管票据和未完成的同步授权。下次登录使用新密码，可重新选择信任设备。若提交后断网，先用新密码核对结果，不要反复提交。

`PUT /api/v2/auth/password` 仅接受当前已解锁工作台的授权请求。请求体字段为 `oldPassword`、`masterPassword`、`newPassword`，确认值只在客户端比较。旧密码错误、主密码错误和验证过频共用同一条失败提示。此接口与修改凭证库主密码的 `PUT /api/v2/vault/password` 互相独立。

### 忘记连接密码

只有能管理服务器数据目录的管理员可以离线重置。先保存工作并停止服务，使用运行服务的账户和**相同的已有数据目录**。命令会独占 `server.lock`，服务仍在运行或目录不正确时会拒绝执行。不要删除锁文件。停服会结束内存中的终端会话和草稿。

原生部署示例沿用下文的目录。在仓库根目录执行以下命令，按提示输入两次新密码，终端不回显。不要将密码写入命令行参数。容器部署请使用[容器离线重置步骤](container-deployment.md#修改与重置连接密码)。

```sh
QTERM_DATA_DIR="$PWD/.server-data" ./crates/target/release/qterm-server reset-password
```

如需恢复当前部署文件指定的初始密码，改用以下命令并输入大写 `RESET` 确认。哈希文件模式可将 `QTERM_PASSWORD_FILE` 换成 `QTERM_PASSWORD_HASH_FILE`，只启用其中一个变量。

```sh
QTERM_DATA_DIR="$PWD/.server-data" \
QTERM_PASSWORD_FILE="$PWD/.server-secrets/password" \
./crates/target/release/qterm-server reset-password --use-initial
```

确认命令成功后，按原启动方式重启服务并重新登录。离线重置不要求旧连接密码或主密码，也不会解锁、清空或重加密凭证库。若同时忘记主密码，仍需单独使用凭证库恢复文件。服务端没有免认证的远程重置接口。拥有服务账户文件权限的管理员可修改认证状态，请限制主机和容器管理权限。

### 存储与升级

未改密的旧部署继续使用原密码文件。首次在线修改或离线重置时，服务在 `QTERM_DATA_DIR/auth/login-password.json` 原子写入版本、修改时间和带盐的 Argon2id 哈希或使用初始密码的标记。原始部署文件始终保留，启动时仍须可读且格式有效。自定义密码生效期间，修改部署文件不会覆盖它。恢复初始密码后，重启会再次读取部署文件。

备份和恢复时保留整个数据目录（包括 `auth/`）以及单独的初始化密码文件。已存在的 `auth/` 中缺失或损坏的记录会阻止启动，可用离线重置命令修复。不要删除整个 `auth/`，缺少该目录的旧备份按未改密的部署处理。回退到不支持此功能的版本会重新使用部署密码，回滚前应先更换可能泄露的初始密码。

## 终端锁与数据暂停

服务器只允许一个客户端拥有工作台。短暂掉线时保留约 30 秒的占用宽限，其他客户端仍可主动接管。接管票据 2 分钟有效。有效性、访问代次、Origin 和凭证均由服务端校验。锁定、接管或访问状态未知时遮蔽工作区，停止数据流、Git 订阅和业务重连。控制通道继续处理锁状态、撤销、解锁和退出。解锁后重新查询清单和工作区，旧任务不能把结果投递给新环境。

终端新建、续接和 Git 订阅统一使用版本 2。单独的终端连接中断时，客户端直接通过 `/api/v2/runtime/attach` 提交 `instanceId`、`sessionId` 和 `runtimeKey`，无需先查询会话清单。服务端校验访问权限和目标。`sessionGone` 或 `sessionMismatch` 停止重试，`instanceChanged` 需要重新登录。连接繁忙时按 HTTP 429 的 `Retry-After` 退避。每次成功续接仍使用完整终端快照。每个环境最多同时恢复 4 个窗格，其中后台窗格最多 2 个。恢复完成前禁止键盘输入，掉线不重发按键。

快照和实时输出共用 256 KiB 的流量窗口。桌面端只确认终端已消费的数据，累计 64 KiB 或等待 20 毫秒后发送一次 ACK，字节数为本批增量。控制、终端和 Git 通道每 10 秒发送心跳，服务端按 30 秒检查空闲，客户端接收超时为 35 秒。初始化和会话清单请求限时 15 秒，草稿 90 秒，传输、二进制预览和 Git 等长操作 660 秒，普通业务请求 30 秒。

服务端以私有标准输入输出启动同一个程序的 `screen-worker` 子命令。每个画面由 Rust 网格解析，离线也会响应终端查询。客户端重放不会重复答复、写剪贴板或发送通知。画面进程故障时优先用检查点和有界尾部记录恢复，无法恢复时向客户端报告错误。整个服务进程重启会结束内存会话。

## 文件、Git 与网络 Block

- 文件和目录可以选择或拖入上传。下载使用一次性票据，目录打包为 TAR。保存时校验文件版本，外部修改会触发冲突。工作区和文件草稿各自有服务端版本。草稿仅在内存中保存，断开前请确认文件已写入或草稿同步完成。
- 草稿首次写入或文件元数据改变时发送完整快照，原文和正文相同可用 `original: null` 省去重复文本。已有草稿写入时必须携带当前 `draftId`，即使窗格键被复用也不能套用旧草稿的修改。随后用 `{operationId, draftId, revision, edit: {offset, remove, insert}}` 表示相对于上次确认内容的单段替换，偏移和删除长度按 UTF-8 字节计算。服务端校验草稿版本与字符边界，版本冲突返回 409，本机保留尚未同步的修改。读取始终返回完整快照。
- 原文、正文各限 2 MiB，元数据限 64 KiB。草稿路由单独为 JSON 转义预留空间，其他路由的请求上限不变。服务端最多保存 64 个草稿条目，正文、原文和元数据合计最多 16 MiB。
- Git 面板按当前环境执行操作，订阅仅在可访问时打开。转发和 SOCKS5 的监听位置取决于 SSH 连接归属。默认容器使用 host 网络，应用内显示的服务端环回监听仅供服务主机使用。HTTP 反向代理不会自动转发这些 TCP 端口。恢复布局不启动转发。
- 粘贴截图和文件会将内容暂存到目标环境，然后插入已引用的路径，不自动执行。可用 Esc 取消，后续按键排队。暂存内容需要长期保存时请复制到工作目录。
- 内嵌浏览器已移除。旧版布局中的 Web 节点仅显示可关闭的占位，保留原布局字段，不加载网页、历史或代理。

## 日志记录

在标题栏点击「日志记录」，或从「服务环境 → 日志记录」打开。仅已认证且未锁定的当前所有者可以查询。

- 「同步记录」从本机读取与当前服务端最近 30 次成功同步，可按同步方向筛选，查看时间、新增、更新和跳过的数量。
- 「访问日志」从当前服务端查询，可按时间、事件或结果筛选，翻页并查看详情。

服务端记录登录成功/失败、连接密码修改与离线重置、等待接管确认、恢复访问、接管、退出、客户端连接/断开/权限撤销、凭证库初始化/解锁/锁定/主密码修改/恢复重置/清除、工作台锁定/解锁以及被拒绝的 API 访问。自动锁定只在实际锁定发生时记录；登录、恢复、接管、连接断开、退出或工作台锁定引起的连带凭证库锁定包含在对应操作中，不重复生成锁定记录。普通数据请求、心跳与终端内容不记录。结果描述操作是否成功，例如「登录认证成功、等待确认接管」尚不代表已获工作台访问权限。

日志保存时间、事件/结果/标准原因、来源 IP、最长 256 字符的 User-Agent，以及独立生成的会话关联号。不记录访问密码、主密码、Cookie、访问令牌、接管/下载票据、请求正文或 URL 参数。来源信息来自网络连接和客户端声明，不代表实名用户。默认忽略转发头；只有 `QTERM_TRUSTED_PROXIES` 中列明的直接代理 IP 才允许读取 `X-Forwarded-For`，从右向左跳过可信代理，并在第一个不可信地址处停止。例如 `QTERM_TRUSTED_PROXIES=127.0.0.1,::1`；仅支持明确 IP，不支持 CIDR，最多解析 16 跳。代理必须规范追加或覆盖转发头。

日志在数据目录的 `logs/access/` 中以 JSONL 持久化，重启可继续查询。单文件约 5 MiB 或按天轮转，整体最多 50 MiB，最长保留 30 天；达到上限先删除旧文件，因此高频访问时可能不足 30 天。Unix 目录权限为 0700，文件为 0600。日志使用有界后台写入队列，写入后同步文件；异常断电或进程被强制终止可能丢失尚未写出的队列事件。队列满、磁盘故障或损坏记录不阻断认证，列表显示记录异常及本次服务进程检测的缺失数量；写入失败也会输出服务端错误。异常状态保留至进程重启，已损坏记录再次读取时仍会提示。日志不提供界面清除功能，不属于防篡改审计存储；服务账户本身可访问该目录。

开发验收：构建 `qterm-server` 后运行 `python3 scripts/test-server-access-log.py`（需要 Python `websockets`），在临时目录中验证真实 HTTP/WebSocket 登录、接管与撤销、来源 IP、筛选、敏感信息排除和重启持久化。

## 数据与边界

`GET /api/v2/settings` 返回当前环境的安全和终端设置及读取警告。修改分别使用 `PUT /api/v2/settings/security` 和 `PUT /api/v2/settings/terminal`。主题、字体预设和字号由桌面端在本机保存，服务端不再读写旧的 `device/appearance.json` 或提供 `/settings/appearance`。现有连接、凭证和主机信任数据无需迁移。

部署目录的 `./data` 绑定到容器 `/data`，其中保留 `data/connections.json`、`data/network-forwards.json`、`data/secrets.vault`、`device/known-hosts.json`、`device/workspaces.json`，安全及终端设置分别保存在 `data/settings.json` 和 `data/terminal-settings.json`，临时文件在 `cache/`。容器默认以 root 运行，Shell 使用 `/data/home` 作为持久化主目录；内置 UID/GID 10001 的 `qterm` 账户使用 `/data/users/qterm`。容器启动时会为已有数据目录补建这些 HOME。镜像不预装开发工具；按需安装、账户切换与备份细节见 [本地容器部署](container-deployment.md#精简运行环境)。同一数据目录只允许一个服务进程。停止容器后备份宿主机整个 `./data`，恢复到空目录；同时离线保存恢复密钥及登录密码配置文件。升级前先备份，不能让桌面与服务器同时写入同一目录。

登录 Cookie 为 HttpOnly、SameSite=Strict，HTTPS 下使用 Secure / `__Host-` Cookie。单次登录最多有效 8 小时。使用设备密钥重连时，新会话不会超过原有的 24 小时信任期限。主密码解锁仍遵循共享凭证库自动锁定规则。登录限流、Origin 检查、客户端访问凭证与 WebSocket 身份/会话所有权检查均在服务端执行。接管同时阻止旧客户端之后的终端输入、尺寸调整、文件/配置修改和退出请求。已被服务端接受的操作可能完成，不做事务回滚。下载使用短期、一次性且绑定当前访问代次的票据，接管时清除。

验证限流采用每实例内存滑动窗口：每类验证任意连续 60 秒最多放行 5 次，成功和失败均占用名额；超限请求不执行验证、不延长窗口，成功不清空预算，客户端刷新、重新登录或接管不重置预算，服务重启会重置。修改连接密码和配置同步授权各有独立额度，且两者均同时消耗访问密码与主密码额度。访问密码、主密码、恢复密钥和导入私钥口令分别计数；凭证库解锁、终端解锁和修改主密码共享主密码预算，重新导入私钥也不能通过更换草稿 ID 绕过口令预算。该限制不适用于 SSH 后台重连或已保存密钥的正常使用。进入验证路由的请求在请求体解析前占用名额，因此无效参数也可能消耗预算；Origin 和已登录身份检查在计数前执行。

超限与对应凭证验证失败对外使用相同状态码、错误码和消息，不返回剩余次数或 `Retry-After`；恢复文件格式错误统一映射为恢复密钥不匹配。服务端访问日志仍区分限流拒绝。失败响应的共同目标时间为进入验证中间件后 1000–1255 毫秒，使用系统随机源产生抖动；业务锁和计算许可释放后异步补足剩余时间，计算本身超过目标时不额外等待。这是降低时序差异的初始参数，不是恒时保证，部署时需要结合实际 KDF 延迟和负载校准 `verification.rs` 中的基础耗时。最多同时保留 64 个验证/延时请求，超过此独立资源上限返回 `503 busy`，不检查或消耗次数预算。全实例预算可能被外部请求占满而暂时阻止正常登录。


### 实例限制

- 面向受信任的单用户管理场景，不支持多用户、权限角色或跨实例迁移。保留状态属于同一服务进程，服务重启、容器重建、主机重启后无法恢复原进程或内存草稿；持久化配置及布局仍保留。远端 SSH 自身断线也不能恢复原 SSH 进程。
- 每实例最多 32 个保留会话（含已退出、等待明确关闭的终端）、32 个终端 WebSocket、8 个客户端在线状态 WebSocket、4 个文件传输/待领取下载，单文件下载上限 128 MiB，传输最长 10 分钟。下载票据 60 秒有效且只能领取一次。
- 每个终端限制为 500 列 × 300 行；滚动历史最多 2,000 行且受 65,536 历史单元格预算约束。单个视图最多 256 KiB 未确认输出；慢客户端落后时重新接入最新屏幕，后台任务继续运行。文件草稿单份小于 4 MiB、总计最多 16 MiB / 64 份，仅存于服务内存。
- 系统 SSH Agent、SSH 配置文件导入和本机配置目录迁移仅供桌面本机环境。服务端数据目录由部署管理。凭证库支持初始化、锁定/解锁、密码轮换、恢复文件重置和清除。
- 登录用户可通过本地终端及文件接口操作服务账户有权访问的文件；部署账户应按实际用途配置权限。容器默认只暴露自身文件系统，不挂载宿主机根目录或 Docker socket。

## 原生服务测试包

在项目根目录执行 `python scripts/package-server.py` 或 `make package-server`，会用锁定的 Rust 依赖构建当前主机的 Windows x64 或 Linux x64 测试包和 SHA-256 文件。输出到 `crates/target/candidates/`。归档只含程序、运行依赖清单、说明和许可证。打包脚本对自建归档解包后检查架构、文件内容和密码哈希子命令，不启动监听或发布版本。两类主机的启动方法见[本机试用](../crates/qterm-server/README.md)。部署新版本镜像仍使用独立的服务流水线。

## 在 Linux 上原生提供 API

准备一行服务登录密码或完整 Argon2id 哈希。`QTERM_PASSWORD_FILE` 接受这两种格式。兼容变量 `QTERM_PASSWORD_HASH_FILE` 仅接受哈希。两个变量只能设置一个非空路径。

```sh
mkdir -p .server-secrets
chmod 700 .server-secrets
vi .server-secrets/password
chmod 600 .server-secrets/password
cargo build --manifest-path crates/Cargo.toml --release --locked -p qterm-server
QTERM_LISTEN=127.0.0.1:8080 \
QTERM_PUBLIC_ORIGIN=http://127.0.0.1:8080 \
QTERM_PASSWORD_FILE="$PWD/.server-secrets/password" \
QTERM_DATA_DIR="$PWD/.server-data" \
./crates/target/release/qterm-server
```

可将该可执行文件复制到系统库兼容且同架构的主机。运行环境需要 Shell，并按业务需要准备 Git 等程序。无需部署网页或单独的画面程序。服务进程需要能启动自身子进程。公网部署请使用 HTTPS 代理，保留 Origin、Upgrade 及双向 WebSocket 流。原生服务未指定数据目录时使用系统应用数据目录下的 `QtermServer`。

## 本地开发与检查

从仓库根运行 `mise run dev-server`，默认监听 `127.0.0.1:8080`。没有配置登录密码文件时，首次启动会提示设置密码并将哈希保存到 `.server-secrets/password`。已有密码文件也可以继续使用 `make dev-server`。启动选项见[开发指引](DEVELOPMENT.md#api-与共享-rust-库)。

在另一终端运行 `mise run dev`，通过「服务环境」连接 `http://127.0.0.1:8080`。停止服务前保存工作，退出会丢失内存会话。检查入口如下。

```sh
curl -fsS http://127.0.0.1:8080/healthz
make check-server
cargo build --manifest-path crates/Cargo.toml --locked -p qterm-server
python3 scripts/test-server-local.py
python3 scripts/test-server-screen-recovery.py
cargo test --manifest-path crates/Cargo.toml --locked -p qterm-client --test live -- --ignored --test-threads=1
```

普通服务端测试覆盖在线改密、重启、并发、存储错误和离线重置。编译服务端后，可在 `crates/` 内运行 `cargo test --locked -p qterm-client --test live login_password_rotation -- --ignored` 验证真实登录。在图形桌面进入 `desktop-gpui/`，运行 `cargo test --locked -p qterm-desktop --test server real_window_changes_login_password -- --ignored` 验证改密弹窗、设备密钥清理和终端保持在线。两项测试使用临时目录，可设置 `QTERM_TEST_BINARY` 指向测试服务端的绝对路径。

Python 验收使用 3.11 以上和 `websockets==13.1`。Windows 验收另需 `psutil==7.0.0`，用于检查测试子进程退出。画面进程故障测试支持 Linux 和 Windows，仅操作刚创建的回环实例。OpenSSH 和容器全套验收见 [服务工作流](../.github/workflows/server.yml)。`pnpm test:protocol` 可额外对照 xterm 样例并验证画面进程。服务编译和运行无需 Node.js。
