# GPUI 候选包的签名与公证

[发布流程](release.md) · [桌面打包](../scripts/package-gpui.py) · [签名实现](../scripts/gpui_signing.py) · [回归测试](../scripts/test-gpui-signing.py)

默认命令和 GPUI 工作流都不使用发行凭据，也不会提交 Apple 公证。手动运行只上传候选包，匹配版本的 `v*` 标签推送会发布相同签名策略的 GitHub Release。需要真实身份的步骤只由获授权的发布人员在可信工作树和对应的发行机上执行。不要把生产凭据放入 PR 测试。

以下命令均从仓库根目录运行。自动发布覆盖 Apple Silicon 和 Windows x64。Intel Mac 和 Linux 的步骤用于本地构建。默认预览输出在 `desktop-gpui/target/candidates/`，指定发行签名参数时输出在 `desktop-gpui/target/signed-candidates/`。也可用 `--output` 选用全新的目录。签名与校验均在临时目录进行，失败时中止本次交付。已有目录可能仍保留上次成功的产物，检查进程退出码和本次校验值。

## Windows x64

准备 Windows SDK 的 `signtool.exe` 和 WiX 3，并将工具加入 PATH。下列变量分别是当前用户证书存储内目标证书的 40 位十六进制指纹和已批准的 RFC 3161 时间戳服务 URL。禁止把令牌或口令放进 URL。

```powershell
python scripts/package-gpui.py --verify-window --msi `
  --windows-certificate "$env:QTERM_CERT_THUMBPRINT" `
  --windows-timestamp "$env:QTERM_TIMESTAMP_URL"
```

[SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool) 使用 `/sha1` 选择证书，文件和时间戳摘要采用 SHA-256。先签暂存的 EXE 并验签，再打包，解压复核 EXE，最后签署和校验 MSI。`verify /pa /all /tw` 返回的错误和警告都会阻止输出。运行时会向指定服务请求时间戳。ZIP 本身使用包外 SHA-256，Authenticode 覆盖解压后的程序和独立安装包。

在独立 Windows 测试机用 `Get-AuthenticodeSignature` 核对程序、安装包的状态、证书指纹和时间戳签名者。完成相邻版本升级、回装、独立配置与卸载后保留数据的实机验收。

## macOS ARM64 与 Intel

在两台对应架构的发行机分别准备 Xcode、Metal 工具和 [Developer ID Application 签名身份](https://developer.apple.com/documentation/xcode/creating-distribution-signed-code-for-the-mac/)。`QTERM_DEVELOPER_ID` 是包括团队标识的完整证书名称。签名会请求安全时间戳并启用 Hardened Runtime。

```sh
python3 scripts/package-gpui.py --verify-window --macos-identity "$QTERM_DEVELOPER_ID"
```

仅签名时不会提交程序。经授权向 Apple 提交公证后才使用下面的命令。需事先按 [Apple 公证流程](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow) 在钥匙串中建立 `notarytool` 配置。参数使用配置名称，勿传入口令。运行环境需有 `syspolicy_check`。

```sh
python3 scripts/package-gpui.py --verify-window \
  --macos-identity "$QTERM_DEVELOPER_ID" \
  --submit-for-notarization "$QTERM_NOTARY_PROFILE"
```

第二条命令会重新构建并将签名后的应用 ZIP 上传到 Apple。仅当公证结果为 `Accepted` 才把票据附加到应用，随后生成最终 ZIP。在解压后的应用上检查票据、分发策略以及签名。仍需在干净的目标机用正常下载路径复核首次打开和离线打开，勿清除隔离属性。

## Linux x64

准备 GnuPG。`QTERM_GPG_SIGNING_KEY` 为实际用于签名的完整密钥或子密钥指纹。脚本按[完整指纹精确选择密钥](https://www.gnupg.org/documentation/manuals/gnupg/Specify-a-User-ID.html)，对最终的 tar.gz 生成 ASCII 分离签名 `.asc`，核对验签结果和[签名者指纹](https://github.com/gpg/gnupg/blob/master/doc/DETAILS)。签名与归档都有独立校验和。

```sh
python3 scripts/package-gpui.py --verify-window --linux-signing-key "$QTERM_GPG_SIGNING_KEY"
```

分发时一并提供 `.asc`。接收方先通过可信渠道确认签名者指纹并准备公钥，再运行 `gpg --verify "$archive.asc" "$archive"`，明确传入签名与归档两个路径。核对结果和预期指纹。参照 [GnuPG 验签说明](https://www.gnupg.org/documentation/manuals/gnupg/Operational-GPG-Commands.html)。

## 当前验证范围

`python scripts/test-gpui-signing.py` 测试参数校验、调用顺序、警告、公证拒绝与错误指纹。额外指定 `QTERM_TEST_GPG=1` 时，使用临时密钥目录和一次性身份，实测分离签名、错误指纹与修改后的文件。该场景需要 `gpg` 和 `gpgconf`，不会使用发布密钥。

Windows 11 上的 GnuPG 2.2.29 和隔离的 Debian 12 上的 GnuPG 2.2.40 均通过 8 项打包测试。测试使用模拟的可执行文件头，实际执行归档、签名、验签与校验和计算。模拟签名失败时，原有候选包保持不变，新 ZIP 与 MSI 均不交付。另用 Windows SDK 检查普通 EXE 和 MSI，均被识别为未签名。Windows 成功签署与 Apple 流程仅验证脚本调用及错误处理，仍需真实凭据和目标机。当前没有已签名的发行包，也未向公证服务提交应用。
