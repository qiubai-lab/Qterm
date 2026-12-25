# 发布流程

本文说明兼容桌面安装包、GPUI 独立候选包和远程 API 镜像的发布。正式桌面流水线为 `.github/workflows/build-desktop.yml`，原生候选流水线为 `.github/workflows/gpui.yml`，服务端流水线为 `.github/workflows/server.yml`。

## 触发方式

- **推送 `v*` 标签**：构建 macOS ARM64、macOS Intel、Windows x64、Linux x64 四个平台的安装包，并将产物发布到与标签同名的 GitHub Release。
- **手动触发（workflow_dispatch）**：只构建并上传为 workflow artifacts（保留 14 天），**不会**发布 Release，用于验证打包改动。

## 发布前检查

macOS 正式构建（含 `make install-local`）优先使用 **SDK 27.0**，也支持 **SDK 26.5**。`pnpm tauri build` 在当前选中的工具链中按此顺序探测，核对版本和路径。可以用 `DEVELOPER_DIR` 指定要使用的 Xcode。

`pnpm tauri dev` 使用相同的优先顺序。如果两个 SDK 都不可用，开发模式还可选用当前工具链的默认 SDK，要求版本至少为 26.5，并提示可能存在原生窗口差异。

CI 在 `macos-26` 和 `macos-26-intel` 上探测版本化的 Xcode 安装及当前工具链，按实际选中的 SDK 版本区分 Rust 构建缓存。发布流水线用 `xcrun vtool -show-build` 核对最终二进制记录的 SDK 版本。

交通灯依赖 AppKit 的原生控件尺寸。改动原生窗口时，在两个支持的 SDK 下分别运行 `pnpm tauri build --bundles app`，检查初次打开、调整窗口大小、全屏返回后的交通灯对齐。发布前可手动触发 workflow 验证两种 macOS 架构。

1. `main` 分支最近一次 CI 全绿，尤其是四个平台的 Desktop build。
2. 本地通过全部质量门：

   ```bash
   pnpm check
   cd src-tauri
   cargo fmt --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test --all-targets --all-features
   ```

3. 修改唯一版本源 `src-tauri/Cargo.toml` 的 `package.version`，然后运行一次 `cargo check` 刷新 `Cargo.lock` 并一并提交。Tauri 安装包版本会自动读取该 Cargo 包版本。

版本号遵循语义化版本，标签格式为 `vX.Y.Z`，并与 `Cargo.toml` 的版本一致。标签发布流水线会在构建前自动校验二者；不一致时发布立即失败。

## 发布步骤

```bash
git switch main && git pull

# 更新 src-tauri/Cargo.toml 并运行 cargo check 后提交
git commit -am "chore: release v0.2.0"
git push origin main

# 打附注标签并推送
git tag -a v0.2.0 -m "v0.2.0"
git push origin v0.2.0
```

推送标签后，在 Actions 页的 **Build desktop artifacts** 工作流中观察执行结果。Release 发布成功后，按[发布后：更新 Homebrew tap](#发布后更新-homebrew-tap)同步更新安装渠道。

## 流水线行为

- `validate-release-version` job：标签触发时读取 Cargo 包版本并校验标签；手动触发时直接通过。
- `build` job：版本校验通过后四个原生 runner 并行构建（`fail-fast: false`，单平台失败不影响其他平台），产物先上传为 workflow artifacts，命名为 `qterm-{平台}-{commit sha}`。
- `release` job：仅在标签推送（`refs/tags/v*`）时运行，等待全部平台构建成功后，下载所有 artifacts 并通过 `softprops/action-gh-release` 把安装包附加到该标签的 Release。该 job 单独持有 `contents: write` 权限。
- Release 标题与正文由 action 默认生成，发布后可手动在 Releases 页面编辑补充更新说明。

流水线只收集最终安装包（见各平台 `bundlePath` glob），Tauri 的中间产物（如 AppDir 内容、`.app` 目录、构建用共享库）不会进入 workflow artifacts 和 Release：

- macOS ARM64：`.dmg`
- macOS Intel：`.dmg`
- Windows x64：`.msi`、NSIS `.exe`
- Linux x64：`.AppImage`、`.deb`、`.rpm`

## 发布后：更新 Homebrew tap

macOS 用户可以通过 Homebrew tap [qiubai-lab/homebrew-tap](https://github.com/qiubai-lab/homebrew-tap) 安装 Qterm。cask 会在安装后自动移除隔离属性，规避未公证应用的 Gatekeeper"已损坏"提示。每次 Release 发布后需要手动同步 tap 中的 cask 定义。

1. 获取新版本 dmg 的 SHA-256，两种方式任选其一：

   - **从 Release 页面直接复制**：打开对应 Release，展开 `Qterm_*_aarch64.dmg` 资产，复制其 `sha256:` Digest 值（GitHub 会为每个资产自动计算）；
   - **本地下载后计算**（以 `v0.1.3` 为例，注意替换版本号；先确认 Release 页面资产已齐全）：

     ```bash
     curl -fsSL -o /tmp/qterm.dmg \
       https://github.com/qiubai-lab/Qterm/releases/download/v0.1.3/Qterm_0.1.3_aarch64.dmg
     shasum -a 256 /tmp/qterm.dmg
     ```

2. 在 `homebrew-tap` 仓库中修改 `Casks/qterm.rb` 的两处字段并提交推送：

   - `version`：改为新版本号（不含 `v` 前缀）；
   - `sha256`：改为上一步获取的值。

3. 验证安装渠道：

   ```bash
   brew update
   brew upgrade --cask qterm          # 已安装的用户
   brew install --cask qiubai-lab/tap/qterm   # 首次安装
   ```

## 失败处理

- **某个平台构建失败**：`release` job 因 `needs: build` 不会执行，不会产生半成品 Release。修复问题后删除远端标签重新推送：

  ```bash
  git push --delete origin v0.2.0
  git tag -d v0.2.0
  # 修复并提交后重新打标签
  git tag -a v0.2.0 -m "v0.2.0"
  git push origin v0.2.0
  ```

- **release job 失败但构建成功**：可直接在 Actions 页重跑失败的 job，action 会将产物附加到已有（或新建的）同名 Release。
- **撤销已发布的版本**：在 Releases 页面删除对应 Release，再按需要删除远端标签。

## 注意事项

- 不要在 CI 未绿、Cargo 版本未提交的情况下打标签；标签推送即发布，没有二次确认。
- workflow artifacts 仅用于调试，14 天后自动删除；对外分发一律以 GitHub Release 为准。
- 涉及原生依赖、Tauri 配置或打包的改动，发布前应先用手动触发验证三平台构建。

## GPUI 候选包

正式 `v*` 标签暂时继续分发兼容桌面。GPUI 以 `dev.qterm.gpui` 标识和独立配置目录运行，不触发自动替换或数据覆盖。候选包的验证记录见[实施证据](qb-spec/evidence/QB-20261224-gpui-terminal/README.md)。

1. 在对应平台从干净的工作树执行 `python scripts/package-gpui.py --verify-window`。脚本核对版本、依赖图与打包内容，解包后使用临时配置测试真实窗口。无屏幕环境参照 [GPUI 工作流](../.github/workflows/gpui.yml) 运行。
2. Windows 另可使用 `python scripts/package-gpui.py --msi --verify-window` 同时生成每用户安装包。需要 WiX 3.14.1，可通过 `--wix-bin` 指定工具目录。安装包使用独立的预览升级系列，安装在 `%LOCALAPPDATA%\Qterm GPUI Preview`。相同版本号可更新，较早版本需先卸载再装。程序与 ZIP 内容一致。卸载保留配置。用专用测试机按[安装验收说明](qb-spec/evidence/QB-20261224-gpui-terminal/reproduce.md#Windows-安装与回装)检查快捷方式、覆盖和回装。
3. 手动运行 **GPUI preview** 可构建 Windows x64、Linux x64 和 macOS 两种架构的独立候选包。下载与平台匹配的归档及 SHA-256 校验文件。它们只作为内部构建保留 14 天，不发布到 Release。手动开启 `desktop_smoke` 可在支持图形会话的 Windows 和 macOS 机器上启动候选包并验证窗口。Windows 的剪贴板测试需要创建私有窗口站的权限。macOS 会在临时应用目录验证安装、替换、回装和移除，详见[测试步骤](qb-spec/evidence/QB-20261224-gpui-terminal/reproduce.md)。默认打包仅为 macOS 使用临时签名。[独立签名与公证流程](gpui-signing.md)须由获授权的发布人员显式启用。
4. 在含基线提交的副本运行 `python scripts/test-gpui-migration.py`。该脚本提取旧版核心，在临时目录验证双向读取、目录互斥、备份和未来版本保护，不接触用户的目录。另在各目标平台验证安装、升级、卸载与回装，记录真实输入法、缩放及 GPU 结果。
5. 退出候选版前保存编辑并关闭不再需要的本地会话，保留快照。回退时使用旧桌面自己的配置或停机备份。更早版本没有目录锁，禁止同时打开同一个目录。正式标签切换需完成[发布门槛](qb-spec/plans/QB-20261224-gpui-terminal.md)后再单独评审。

## API 容器镜像发布

API 镜像与桌面 `v*` 标签发布相互独立。推送到 `main` 后，先执行质量与运行时检查，再构建、验收容器并自动发布到 GHCR。`dev`、`dev-webruntime` 的 push 和所有 PR 只执行 **Linux quality and runtime acceptance**，跳过容器构建与发布。维护者也可以在 `main` 手动触发：

1. 将待发布代码及 `.github/workflows/server.yml` 合入 `main`（合并产生的 push 会自动发布，无需再手动运行）。
2. 需要重新发布时，打开仓库 Actions → **Remote API server** → **Run workflow**，选择 **main**。
3. 保持 `publish_image` 勾选并启动。取消勾选则执行完整验收但不发布。
4. 全部 job 成功后，从 **Container (linux/amd64)** 的 Summary 取得标签及 digest。使用该 digest 可以固定本地部署版本。

也可以使用已登录的 GitHub CLI：

```sh
gh workflow run server.yml --ref main -f publish_image=true
gh run list --workflow server.yml --branch main --event workflow_dispatch --limit 5
gh run watch RUN_ID --exit-status
```

GitHub 要求 workflow 文件存在于默认分支，才会提供网页的 **Run workflow** 入口。手动选择其他分支时只执行质量与运行时检查，即使勾选 `publish_image` 也不会构建或发布镜像。

流水线使用当前仓库的 `GITHUB_TOKEN` 登录 GHCR，不需要额外保存 PAT。只有容器 job 声明 `packages: write`；非 `main` 分支、PR 和取消勾选 `publish_image` 的手动运行不执行登录或推送。仓库/组织策略必须允许 GitHub Actions 写入 packages；若同名包已有独立权限，在该包的 **Manage Actions access** 中授权此仓库写入。首次发布后如需匿名拉取，请将包 visibility 设为 public；流水线不修改包可见性。

| 标签 | 行为 |
| --- | --- |
| `ghcr.io/qiubai-lab/qterm:main` / `:latest` | `main` 分支 push 自动发布或手动发布成功后更新 |
| `ghcr.io/qiubai-lab/qterm:sha-<完整 commit SHA>` | 追踪源码版本；重跑同一提交可能因基础镜像变化得到不同 digest，严格固定版本使用 digest |

不再发布 `dev`、`dev-webruntime` 或其他分支标签，也不支持直接发布 Git tag；最终标签以 Summary 为准。GHCR 仓库路径自动转为小写，fork 仓库会发布到自己的 owner/repository，需要相应修改部署的 `QTERM_IMAGE`。

服务端 CI 仅发布 **Linux AMD64** 镜像。

1. **Linux quality and runtime acceptance** 在 `crates/` 运行 Rust 格式检查、测试和 Clippy，构建服务并验证 HTTP、WebSocket、PTY、真实 OpenSSH、SFTP、Git、剪贴板、访问日志、所有权与画面进程恢复。所需 Python 客户端属于验收工具。
2. **Container (linux/amd64)** 在 `main` 的 push 或手动运行中构建镜像。验证容器入口、PTY 保留、画面进程退出恢复、接管、文件与 Git、剪贴板、Compose 健康检查、网页路径 404、无私有 Node、root/跨 UID、端口配置及持久化。只推送同一个已验收的镜像。推送失败后重跑需要重新构建和验收，固定部署版本请使用 digest。

服务端完全由 Cargo 构建。兼容桌面与官网仍需前端质量检查，`pnpm test:remote` 覆盖兼容桌面的远程服务适配，`pnpm test:protocol` 用 xterm 验证 Rust 快照。二者均不为服务镜像生成网页。

部署、清理旧网页缓存与回滚见[本地容器部署](container-deployment.md)。
