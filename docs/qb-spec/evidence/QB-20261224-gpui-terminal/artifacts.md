# Windows 与 Linux 本地候选包

这组未签名的 x64 包来自本次工作树，供隔离试用。桌面沿用独立工作区版本 0.7.4，服务器沿用 Rust 共享工作区版本 0.6.0。二者使用同一套 API 契约。版本号仅用于识别工作区，未发布正式版本。不同时间、工具链或平台重建的包可能有不同的校验值。

## 校验本次构建

桌面文件在 `desktop-gpui/target/candidates/`，远程 API 文件在 `crates/target/candidates/`。每个包旁有同名 `.sha256` 文件。产物只保留在构建机器，`target/` 不进入 Git。以下数值按归档文件实际字节计算。

| 文件 | 大小（字节） | SHA-256 |
| --- | ---: | --- |
| `Qterm-GPUI-0.7.4-linux-x64.tar.gz` | 21,284,407 | `58eb4b98ee8d9e0b43640092584c80fab7c47014d929a1f3af0634fd38d51d12` |
| `Qterm-GPUI-0.7.4-windows-x64.msi` | 14,581,760 | `f18a03c96301625cd69a92fbbb85bd385bbb19bc4f6c42094a95d789a1e543ea` |
| `Qterm-GPUI-0.7.4-windows-x64.zip` | 14,112,452 | `8a03ceef312d1bde481a2af250a0cf74f8127662e67e24648ab5d96d57ab06c0` |
| `Qterm-Server-0.6.0-linux-x64.tar.gz` | 5,018,672 | `cbebcbf9af957cffaa7e6272a0fa8797e98080e354aa0d570ef44e1ab918ec2f` |
| `Qterm-Server-0.6.0-windows-x64.zip` | 5,432,637 | `138bdf0a0b00b77d244050b24e8fbaeaf2314742a9dc505754644c3f6de4e213` |

在包所在目录核对，Windows 使用 `Get-FileHash -Algorithm SHA256 -LiteralPath .\文件名`，Linux 使用 `sha256sum -c 文件名.sha256`。校验和可用于核对文件内容，发行签名仍待完成。

## 如何试用

1. 阅读[桌面使用说明](../../../../desktop-gpui/README.md)。Windows 可先解压 ZIP，Linux 先解压 tar.gz。使用新的配置目录，保留兼容版数据。桌面无需同时运行 Qterm Server。
2. 需要远程服务时，单独阅读[启动说明](../../../../crates/qterm-server/README.md)。本机示例只监听 `127.0.0.1`。在桌面「服务」连接配置的来源地址。`/healthz` 用于健康检查，首页应返回 404。
3. 退出前保存数据。测试机的特定安装、升级和回退步骤见[复测记录](reproduce.md)。勿将签名不足的候选包覆盖到生产环境。

## 归档与联测

- [原生归档检查](../../../../scripts/native_package.py)从当前程序遍历正常运行依赖，排除开发与构建专用边。Windows / Linux 桌面清单分别有 515 / 630 个第三方包，服务清单为 308 / 281。四种归档均不携带 WebView、Node、浏览器工作台或用户配置。Linux 桌面另有启动器、图标和局部 XIM 客户端许可。四个归档的二进制、说明、许可证逐字节比对通过。MSI 经反解及隔离安装复验。
- [桌面打包](../../../../scripts/package-gpui.py)在目标系统使用 `--verify-window`，会启动解包后的程序。真实窗口验证全文选择、缩进、撤销、重做、取消缩进、CRLF 和中文保存。随后从外部改动文件，检查草稿没有被关闭，磁盘文件仍保持外部版本。
- [服务打包](../../../../scripts/package-server.py)在目标机上调用解包后的 `hash-password`。本次还在临时目录运行 Windows PowerShell 和 Linux Bash 的试用配置，使用随机密码、回环地址和空闲端口。每台机器连续启动两次，确认密码哈希未变、API 登录成功，`/healthz` 返回 200，`/`、`/index.html`、`/assets/index.js` 和未知页面均为 404。
- Windows 直接使用两个解包程序运行真实 PTY、画面进程异常退出恢复、访问日志和剪贴板传输，另有 2 个 Rust 客户端 live 测试与 2 个 GPUI 真实窗口联测。验证登录、服务器接管、恢复、多来源同名面板隔离及本机会话保留。
- Linux 使用 QEMU 中的 Debian 测试两份归档。本次 12 个 X11 场景、1 次包内启动验证、7 组共 16 个 Rust 集成测试、13 组服务脚本均成功。清空显示环境后独立启动的程序按预期返回 1。另有 5 个 Wayland 场景通过。X11 与嵌套 Wayland、Fcitx5、GTK 门户、XDG 菜单、OpenSSH 和 SFTP 的验证边界见[复测说明](reproduce.md)。未使用生产密钥、用户剪贴板或线上服务器。

## 重建

```sh
python scripts/package-gpui.py --check-graphs
python scripts/package-server.py --check-graphs
python scripts/package-gpui.py --verify-window
python scripts/package-server.py
```

在原生 Windows 上附加 `--msi` 到桌面命令。交叉构建 Linux 包时，两条打包命令均改用 `--cross-linux`，移除 `--verify-window`，并在目标系统单独跑窗口、API 和动态库验收。两项交叉构建使用 Cargo Zigbuild，桌面构建另需目标系统库。正式渠道和签名要求见[发行说明](../../../release.md)。
