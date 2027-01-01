# 终端协议集成

Qterm 保留 OSC 7 目录跟踪、OSC 8 超链接、OSC 52 只写剪贴板，以及 BEL、OSC 9 文本、OSC 777 通知。
通知设置和示例见 [终端通知](terminal-notifications.md)，剪贴板行为见 [终端剪贴板](terminal-clipboard.md)。

终端头部继续显示主机或用户命名，忽略应用标题（OSC 0/2）。OSC 9 数字子命令不会触发文本通知。

旧终端设置 v1–v5 可读取；下次保存升级为 v6，移除旧标题和命令标记字段，保留目录跟踪与历史策略。
本地普通 Shell 直接启动；macOS 的 OSC 7 通过系统 Shell 集成加载，不向输入行写入初始化命令。
SSH OSC 7 与免历史 Bash 保留各自的目录跟踪和启动方式。

## 工作区任务状态

在「系统设置 → 高级」中可分别开关以下三项。默认全部开启，适用于本机所有环境。工作区内任一终端有任务运行时，顶部或侧边工作区标签显示运行标记，不显示百分比。

| 设置 | 显示运行标记 | 取消运行标记 |
| --- | --- | --- |
| [OSC 7501 任务状态](https://www.superlogical.com/rex/docs/build/program-status) | 程序报告 `state=working` | 对应任务报告 `idle`、`blocked`、`done`、`error` 或 `clear` |
| [OSC 133 命令状态](https://learn.microsoft.com/en-us/windows/terminal/tutorials/shell-integration) | Shell 发出 `C` 开始执行命令 | `D` 结束命令，或 `A`、`B` 返回提示符 |
| [OSC 9;4 应用进度](https://learn.microsoft.com/en-us/windows/terminal/tutorials/progress-bar-sequences) | 状态 `1` 带 0–100 的进度值，或状态 `3` 表示进度未知 | 状态 `0`、`2`、`4`。进度值达到 100 本身不会清除标记 |

Qterm 读取已有的协议消息，不安装命令钩子，也不根据回车、进程名称或标题推断任务状态。Shell 需要实际发送 `OSC 133;C` 才能标记命令执行。交互程序进入备用屏幕或开启括号粘贴时，Qterm 会清除外层命令的运行标记，保留程序主动上报的任务状态。

同一终端中，应用上报进度后接管外层命令的运行标记。OSC 7501 的有效状态会清除此前的进度标记，并可用 `id` 区分多个任务。`clear` 清除指定任务及其子任务，未指定 `id` 时清除本终端的所有任务。回到 Shell 提示符或开始下一条命令会清除前一条命令的残留状态。

关闭某项会清除该协议的运行标记，重新开启后从下一次状态上报或会话恢复开始显示。关闭 OSC 7501 后，本机直连终端不再应答其能力查询。通过 Qterm Server 连接时，协议应答仍由服务器负责。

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
