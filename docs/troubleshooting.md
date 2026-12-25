# 故障排查

## 原生桌面与远程服务

- 进入 `desktop-gpui/` 后再运行 Cargo，核对 `rustc -V` 为 1.100.1。用 `cargo run --locked -p qterm-desktop -- --smoke` 区分图形环境问题和配置问题。Linux 检查 X11 或 Wayland 会话、Vulkan 驱动、字体和 D-Bus。失败时保留原桌面与配置。
- 服务端根路径、网页、图标和静态脚本返回 404 是预期结果。检查 `/healthz`，再在桌面输入与 `QTERM_PUBLIC_ORIGIN` 一致的地址。反代需透传 WebSocket 升级，旧静态站点与缓存清理见[部署说明](container-deployment.md)。
- 旧 Web Block 显示停用提示，可以手动关闭。旧缓存不导入，配置打不开时不要覆盖原文件，先用副本核对[旧版数据](../desktop-gpui/README.md#旧版数据)。


## 无法连接

- 确认主机、端口和用户名正确，且网络允许访问 SSH 端口。
- `connectionFailed` 表示 TCP、SSH 握手、PTY 或连接生命周期中断；应用不会显示可能包含敏感上下文的底层错误。
- 密码认证失败后重新输入密码；密码不会保存到连接配置。

## 私钥认证

- 检查所选环境及凭证库锁定状态。在「凭证」中导入私钥，确认连接绑定的是正确的凭证。服务环境中的文件和凭证位于服务主机。
- `privateKeyEncrypted` 表示需要口令；`invalidKeyPassphrase` 表示口令不正确；`unsupportedPrivateKey` 可能表示未验证的密钥或加密算法。
- 当前支持 Ed25519、ECDSA P-256/P-384/P-521 与 RSA 导入。
- RSA 认证只尝试 RSA-SHA2-512/256。只支持旧 SHA-1 `ssh-rsa` 签名的服务器会被拒绝，不会自动降级。

## 主机密钥

- 首次连接必须通过可信渠道核对 SHA-256 指纹后再接受。
- `hostKeyChanged` 会强制阻断。先确认服务器是否重装或轮换密钥，并从独立渠道核对新指纹。
- 应用不读取或修改 `~/.ssh/known_hosts`，信任记录位于对应环境配置目录的 `device/known-hosts.json`。

## SFTP

- 在文件面板确认连接、目标路径和写权限，遇到同名文件时先核对内容或换用新路径。
- 取消传输后先确认任务已停止，再检查源文件与目标目录。进程中断可能留下临时文件。不要直接将未完成的文件作为有效副本。

## 开发与预览

- `make dev` 启动原生桌面。外部环境覆盖工具链时，在 `desktop-gpui/` 下用 `rustup show active-toolchain` 检查实际版本。Windows 安装 MSVC 和 Windows SDK，macOS 检查 Metal 工具。详见[开发指引](DEVELOPMENT.md)。
- `pnpm dev` 和 `pnpm dev:demo` 使用同一站点端口。浏览器中仅有[模拟工作台](browser-demo.md)，刷新会重置数据。连接真实 SSH 或 API 请启动桌面。
- 校验静态产物时，先运行 `pnpm build:site`，再运行 `pnpm check:site`。两次使用相同的 `QTERM_SITE_URL` 和 `QTERM_SITE_BASE`。
