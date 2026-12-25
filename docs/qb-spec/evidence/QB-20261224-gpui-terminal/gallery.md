# Windows 窗口对照

[验收记录](README.md) · [重构计划](../../plans/QB-20261224-gpui-terminal.md)

同一台 Windows 主机，界面缩放 100%，默认窗口客户区 1120×720。截图只包含测试进程自己创建的窗口。主机为回环测试服务，命令、文件和指纹均来自临时数据。锁屏示例无真实口令。旧版的浏览器按钮只保留在基线截图中。

![GPUI 赛博朋克四分屏](windows/split-cyberpunk.png)

## P0 与 P6

基线来自 `f4a755e` 的实际 Tauri 窗口。两端交互路径不同，例如旧版连接面板留在四分屏内，GPUI 的连接测试使用单面板。此处对比状态、信息层级、菜单与焦点，不做逐像素相等断言。旧版没有单独拍摄用户拒绝密钥后的画面。

| 场景 | 主题 | Tauri | GPUI |
| --- | --- | --- | --- |
| 单面板 | 赛博朋克 | [旧版](windows/legacy-single-cyberpunk.png) | [GPUI](windows/single-cyberpunk.png) |
| 单面板 | 深色 | [旧版](windows/legacy-single-dark.png) | [GPUI](windows/single-dark.png) |
| 单面板 | 浅色 | [旧版](windows/legacy-single-light.png) | [GPUI](windows/single-light.png) |
| 四分屏 | 赛博朋克 | [旧版](windows/legacy-split-cyberpunk.png) | [GPUI](windows/split-cyberpunk.png) |
| 四分屏 | 深色 | [旧版](windows/legacy-split-dark.png) | [GPUI](windows/split-dark.png) |
| 四分屏 | 浅色 | [旧版](windows/legacy-split-light.png) | [GPUI](windows/split-light.png) |
| 搜索 | 赛博朋克 | [旧版](windows/legacy-search-cyberpunk.png) | [GPUI](windows/search-cyberpunk.png) |
| 搜索 | 深色 | [旧版](windows/legacy-search-dark.png) | [GPUI](windows/search-dark.png) |
| 搜索 | 浅色 | [旧版](windows/legacy-search-light.png) | [GPUI](windows/search-light.png) |
| 连接中 | 赛博朋克 | [旧版](windows/legacy-connecting-cyberpunk.png) | [GPUI](windows/connecting-cyberpunk.png) |
| 连接中 | 深色 | [旧版](windows/legacy-connecting-dark.png) | [GPUI](windows/connecting-dark.png) |
| 连接中 | 浅色 | [旧版](windows/legacy-connecting-light.png) | [GPUI](windows/connecting-light.png) |
| 主机密钥 | 赛博朋克 | [旧版](windows/legacy-verify-cyberpunk.png) | [GPUI](windows/verify-cyberpunk.png) |
| 主机密钥 | 深色 | [旧版](windows/legacy-verify-dark.png) | [GPUI](windows/verify-dark.png) |
| 主机密钥 | 浅色 | [旧版](windows/legacy-verify-light.png) | [GPUI](windows/verify-light.png) |
| 锁屏 | 赛博朋克 | [旧版](windows/legacy-lock-cyberpunk.png) | [GPUI](windows/lock-cyberpunk.png) |
| 锁屏 | 深色 | [旧版](windows/legacy-lock-dark.png) | [GPUI](windows/lock-dark.png) |
| 锁屏 | 浅色 | [旧版](windows/legacy-lock-light.png) | [GPUI](windows/lock-light.png) |
| 拒绝密钥 | 赛博朋克 | 保留原行为测试 | [GPUI](windows/rejected-cyberpunk.png) |
| 拒绝密钥 | 深色 | 保留原行为测试 | [GPUI](windows/rejected-dark.png) |
| 拒绝密钥 | 浅色 | 保留原行为测试 | [GPUI](windows/rejected-light.png) |

### 高对比度

[黑底](windows/contrast-dark.png) · [白底](windows/contrast-light.png)

对比上表中的普通搜索场景。两张图都通过 `--high-contrast` 进入，搜索命中行用选区色标示，锁定后隐藏终端和搜索内容。未更改 Windows 系统设置。

## 工作区、输入与工具

| 场景 | 检查点 |
| --- | --- |
| [拖拽分屏](windows/drag-cyberpunk.png) | 拖到面板下沿时的落点和半屏预览，释放后仍使用原会话 |
| [窄窗口](windows/narrow-dark.png) · [工作区标签](windows/tabs-dark.png) | 540×418 窗口及多标签下的工具轨和常用操作 |
| [中文预编辑](windows/ime-cyberpunk.png) · [弹窗](windows/dialog-light.png) | GPUI 输入接口合成的未提交文本、焦点与对话框。系统输入法候选窗不在捕获范围 |
| [目录](windows/files-cyberpunk.png) · [编辑](windows/editor-light.png) · [代码](windows/code-dark.png) | 目录与终端并排、行号、选区、有限语法着色 |
| [冲突](windows/conflict-dark.png) · [图片预览](windows/image-light.png) | 外部修改后保留草稿、静态图片展示 |
| [Git 差异](windows/git-dark.png) | 在临时仓库里暂存文件后再次修改，对照暂存与工作区 |

## 在 Windows 复拍

需要可见桌面、Git、Python 3.10 以上及 `psutil`、`Pillow`、`asyncssh`。先按项目开发文档准备前端依赖，并确保 `git cat-file -e f4a755e^{commit}` 可用。历史构建仅在临时导出目录中加入测试入口。避免同时在仓库运行 Vitest，防止发现临时导出的重复测试。

```powershell
python scripts/build-legacy-benchmark.py
Push-Location desktop-gpui
cargo build --locked --release -p qterm-desktop
Pop-Location
python scripts/test-gpui-gallery.py --legacy desktop-gpui/target/legacy/qterm-legacy-bench.exe --native desktop-gpui/target/release/qterm-desktop.exe --output desktop-gpui/target/gallery
```

可只指定其中一个客户端。`PrintWindow` 只读测试进程的 HWND。脚本不会向系统发送全局按键，也不会读取剪贴板。输出目录中的文件仅用于复核，不会自动更新仓库截图。
