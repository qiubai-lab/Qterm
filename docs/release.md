# 构建和发布

`main` 推送用于开发验证，服务端通过检查和容器验收后推送 `:main` 和 `:sha-<完整提交 SHA>`。推送与项目版本一致的 `vX.Y.Z` 标签时，流水线打包桌面客户端，给同一提交的已验收镜像添加 `:vX.Y.Z` 和 `:latest`，并发布 GitHub Release。

| 工作流 | 目标 | 产物 |
| --- | --- | --- |
| [GPUI desktop](../.github/workflows/build-desktop.yml) | macOS Apple Silicon | `Qterm-GPUI-<版本>-macos-arm64.zip`，内含 `Qterm GPUI.app` |
| 同上 | Windows x64 | `Qterm-GPUI-<版本>-windows-x64.zip` 和同名 `.msi` |
| [Remote API server](../.github/workflows/server.yml) | Linux AMD64 | `ghcr.io/qiubai-lab/qterm` |

桌面每份产物附带同名 `.sha256`。当前工作流不发布 Intel Mac 或 Linux 桌面包，这两个平台可[从源码构建](../desktop-gpui/README.md#从源码运行)。早期 Tauri 安装包保留在[历史 Release](https://github.com/qiubai-lab/Qterm/releases) 中。官网和演示由[独立站点工作流](browser-demo.md#github-pages-发布)维护。

## 先在分支上验证

推送待测分支，在 Actions 中选择对应工作流，点击 **Run workflow** 并确认分支。也可以使用以下命令。

```sh
branch=$(git branch --show-current)
gh workflow run build-desktop.yml --ref "$branch"
gh workflow run server.yml --ref "$branch" -f publish_image=false
gh run list --branch "$branch" --event workflow_dispatch --limit 5
gh run watch RUN_ID --exit-status
```

- 桌面手动运行默认执行依赖审计、打包、解包校验和安装测试，跳过调试构建和服务端集成测试。在运行页的 Artifacts 下载 `qterm-gpui-<平台>-<提交 SHA>`，保留 14 天。手动运行不会创建 Release，即使选中标签也一样。
- 勾选 `full_checks` 会加跑完整 Rust 检查、API 和远程会话测试，以及 Windows 旧配置迁移。命令行可加 `-f full_checks=true`。在有图形会话的机器上开启 `desktop_smoke` 会执行完整检查并验证真实窗口，Windows 还会检查剪贴板、保存对话框和可用时的 Microsoft Edit。
- 服务端手动运行会构建并验收镜像，默认不推送。在非 `main` 分支上，即使勾选 `publish_image`，也会跳过 GHCR 登录与推送。

## 依赖审计

两个工作区分别运行 `cargo audit --file crates/Cargo.lock` 和 `cargo audit --file desktop-gpui/Cargo.lock`。桌面锁文件也包含 Linux 依赖。更新时要同时检查 `zbus` 5.x 和 6.x 两条依赖链，当前没有为它们设置审计例外。

## 自动触发范围

`main` 每次推送都会运行[服务端检查](../.github/workflows/check-server.yml)，成功后构建、验收并推送开发镜像。即使只修改桌面代码，发布时也能按提交 SHA 找到对应镜像。`main` 的桌面和站点检查、开发分支推送和 PR 仍按文件路径筛选。

| 改动 | PR 和开发分支 | `main` 推送 |
| --- | --- | --- |
| 原生桌面、打包脚本和图标 | PR 和 `dev` 运行双平台检查 | 额外运行双平台检查 |
| 服务端、Dockerfile 和 Compose | PR、`dev` 和 `dev-webruntime` 验证服务 | 验证服务并推送开发镜像 |
| 共享 `crates/` | 同时触发适用的桌面与服务端检查 | 额外运行双平台检查 |
| 官网、浏览器演示和相关配置 | 面向 `main` 的 PR 验证站点 | 额外验证站点，不上传或部署 Pages |

工作流 YAML 改动也会触发站点任务中的工作流回归测试。普通桌面检查包含格式、Clippy、工作区测试、原生 API 与远程会话集成测试。依赖审计覆盖 `desktop-gpui/Cargo.lock` 和 `crates/Cargo.lock`。只有手动运行和版本标签需要额外编译桌面 release 包。发布官网请在 `main` 上手动运行 `site.yml`。

## 发布桌面和版本化容器

1. 将 [desktop-gpui/Cargo.toml](../desktop-gpui/Cargo.toml) 和 [crates/Cargo.toml](../crates/Cargo.toml) 的 `[workspace.package].version` 同步为 `X.Y.Z`，在两个工作区分别运行 `cargo metadata --format-version 1`，一并提交两个 `Cargo.lock`。
2. 在目标提交上完成分支验证。检查两个平台的下载、升级、卸载与回退。GPUI 仍使用独立的 `dev.qterm.gpui` 和 `~/.qterm-gpui`，先备份，再用副本验证迁移。不要让两个客户端同时写入同一配置目录。
3. 合并至 `main`，等待目标提交的检查和镜像推送成功。在 **Remote API server** 的任务摘要中确认 `sha-<完整提交 SHA>`。连续推送可能取消较早的运行，请选取已完成镜像验收和推送的提交。
4. 从该提交推送 `vX.Y.Z` 标签。工作流检查标签、桌面和服务端版本一致，依赖审计和双平台构建成功后，核验三个安装包及同名校验文件，生成 `SHA256SUMS`。发布脚本按完整提交 SHA 拉取镜像，核对平台和提交号。缺少对应镜像会停止发布，不会回退到 `:main`。
5. GitHub 草稿中七份文件的名称和 SHA-256 全部匹配后，发布脚本按同一个镜像摘要依次推送 `:vX.Y.Z` 和 `:latest`。两个标签的摘要都验证通过后才会公开 Release。发布说明中包含该摘要。

上传或镜像校验中断时，检查失败任务并从同一标签重跑。发布脚本可继续未发布的草稿，拒绝替换已公开的 Release。

本地打包从仓库根目录运行 `python scripts/package-gpui.py --verify-window`。Windows 安装包需要 WiX 3，可加 `--msi`。默认包位于 `desktop-gpui/target/candidates/`。macOS 使用临时签名，未经公证。Windows 默认未签名。参见[签名与公证](gpui-signing.md)和[安装及回退](../desktop-gpui/README.md)。

旧 Homebrew cask 面向早期 DMG。切换该渠道前需要适配 ZIP 内的应用路径和校验值，流水线不会自动修改 tap。

### macOS 安装版图标

CI、`make package` 和 `mise run install-local` 从 [macos 目录](../desktop-gpui/app/assets/icons/macos/) 复制同一份 `Assets.car` 和 `Qterm.icns`。打包时核对源文件和成品的 SHA-256，缺失或不匹配就停止，避免因构建机的 SDK 版本不同而退回带白边的图标。

只有修改 `desktop-gpui/app/assets/icons/` 下的 `icon-source.png` 或 `macos.icon.json` 时才需重新生成图标。在安装了 Xcode 26 或更新版本的 Mac 上运行 `python3 scripts/gpui_macos_icon.py --rebuild`，再用 `mise run install-local` 检查 Finder 和 Dock 中的显示效果。确认后将源文件、两份成品和 `macos/sha256.json` 一起提交。

## 发布 API 镜像

服务端先在 Linux 验证 HTTP、WebSocket、PTY、OpenSSH、文件、Git、剪贴板和画面恢复。随后用 Buildx 构建 `linux/amd64`，加载为 `qterm-server:local` 并验证架构、容器入口、会话、持久化及 Compose 部署。验收通过后给同一镜像打标签并推送，不会再次构建。

如需在 `main` 手动发布，勾选 `publish_image` 或执行 `gh workflow run server.yml --ref main -f publish_image=true`。容器任务用仓库的 `GITHUB_TOKEN` 写入 GHCR。若同名包已有独立权限，在 **Manage Actions access** 中为仓库授权。匿名拉取需要将包可见性设为 public。

成功后在 **Container (linux/amd64)** 的 Summary 查看 `main`、`sha-<完整提交 SHA>` 和 digest。开发测试可在部署目录的 `.env` 中设置 `QTERM_IMAGE=ghcr.io/qiubai-lab/qterm:main`，然后运行以下命令。

```sh
docker compose pull qterm
docker compose up -d --no-build --wait
```

默认的 `:latest` 仅在版本发布流程中更新。重建时基础镜像可能变化，固定部署请使用 `QTERM_IMAGE=ghcr.io/qiubai-lab/qterm@sha256:…`。详见[容器部署与回退](container-deployment.md)。
