# 终端协议集成

Qterm 保留 OSC 7 目录跟踪、OSC 8 超链接、OSC 52 只写剪贴板，以及 BEL、OSC 9 文本、OSC 777 通知。
通知设置和示例见 [终端通知](terminal-notifications.md)，剪贴板行为见 [终端剪贴板](terminal-clipboard.md)。

应用标题（OSC 0/2）、任务进度（OSC 9;4）和 OSC 133 命令标记功能已移除。
终端头部继续显示主机或用户命名，不显示应用上报的标题或进度；普通选区复制保持可用。
OSC 9 数字子命令仍被排除，进度数据不会误触发文本通知。

旧终端设置 v1–v5 可读取；下次保存升级为 v6，移除旧标题和命令标记字段，保留目录跟踪与历史策略。
本地普通 Shell 直接启动；macOS 的 OSC 7 通过系统 Shell 集成加载，不向输入行写入初始化命令。
SSH OSC 7 与免历史 Bash 保留各自的目录跟踪和启动方式。

## 终端标识与颜色

本地终端和 SSH 伪终端继续使用 `TERM=xterm-256color`，不需要安装 Qterm 专用的 terminfo。Qterm 启动本地 Shell 时设置以下变量。

| 环境变量 | 值与用途 |
| --- | --- |
| `QTERM` | `1`，供脚本识别 Qterm，包括 macOS 的系统目录同步模式 |
| `QTERM_SESSION_ID` | 本地会话的 UUID，每次新建会话重新生成，不转发给 SSH 主机 |
| `COLORTERM` | `truecolor`，声明支持 24 位 RGB 颜色 |
| `TERM_PROGRAM`、`TERM_PROGRAM_VERSION` | `Qterm` 和当前构建的版本号 |

macOS 普通 Shell 开启目录同步时，保留 `TERM_PROGRAM=Apple_Terminal`，清除 `TERM_PROGRAM_VERSION` 和 `TERM_SESSION_ID`，以便系统继续加载 OSC 7 钩子。关闭目录同步或使用自带目录钩子的免历史 Bash 时，使用 Qterm 的程序名和版本。

内置 SSH 连接在启用 Shell 集成且识别到 Bash、Zsh、Fish 或 PowerShell 后，通过已有的初始化命令设置程序名、版本、真彩色和 `QTERM=1`。远端免历史 Bash 在启用集成时也会设置这些变量。关闭集成时不额外发送初始化命令。以上设置不修改 Shell 配置文件。

## OSC 52 与 tmux 兼容检查

先按 [剪贴板说明](terminal-clipboard.md) 验证直接本地/SSH 会话，再进入 tmux
使用同一测试命令。tmux 自身必须允许程序设置剪贴板（`set-clipboard on`），
且其外层终端能力包含 OSC 52；具体配置以安装的 tmux 版本为准，参见
[tmux 官方剪贴板说明](https://github.com/tmux/tmux/wiki/Clipboard)。
不要仅凭直接 SSH 成功推断 tmux 配置已经正确。

原生终端协议解析由 `crates/qterm-terminal` 的集成测试覆盖。浏览器演示使用独立的 xterm.js 测试。原生剪贴板和远程 tmux 透传仍需在实际桌面会话中分别验证。
