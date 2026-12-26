# 实验性终端通知

## GPUI 原生桌面

在「系统设置 → 高级 → 终端通知」中，单独开关通知与未读提示、系统通知正文。`device/notifications.json` 控制总开关，`device/notification-content.json` 控制正文。设置在本设备的所有环境中生效。新配置的总开关默认开启，正文默认隐藏，使用已有配置时保留明确保存的选项。文件损坏或包含未知版本时，关闭对应选项并保留文件。关掉总开关会丢弃未完成的通知、清空未读提示。关闭后再开启，旧通知不会重新发送。

本机、SSH 和服务器工作区的提醒都由当前设备投递。切到其他工作区、其他服务器或其他应用后，来源终端会标记未读并请求系统通知。当前工作区内仍可见的非焦点分屏只标记未读。正在操作的终端和已锁定的工作区都不提醒。

## 协议

支持 BEL (`0x07`)、OSC 9 文本、OSC 777 `notify;title;body`。OSC 可以使用 BEL 或 ST 结束。控制串支持 ESC 形式和 UTF-8 编码的 C1 形式，终止 OSC 的 BEL 会随控制串一起消费。OSC 9 数字子命令（包括进度条）不会触发通知。OSC 7 只表示目录；OSC 99 暂不支持。DCS/APC/PM/SOS 内的 BEL 不视为独立提醒，tmux 的封装透传不在首版保证范围。

缓冲回放不补发通知，实时通知会过滤控制字符。连续重复提醒可能受到限流。

## 快速验证

在本机或远程测试终端执行下列任一命令，然后在 5 秒内切到其他工作区或应用，检查未读标记和系统通知。

```sh
sleep 5; printf '\007'
sleep 5; printf '\033]9;需要关注\007'
sleep 5; printf '\033]777;notify;示例;需要关注\033\\'
```

回到并聚焦测试终端应清除未读。关闭总开关后重复命令应不再产生未读标记或系统提醒。普通命令结束、输出停止、OSC 7 更新不会自动产生通知，也不能据此判断任务成功。

## CLI 接入

Qterm 提供接收能力，CLI 必须主动发送信号。以下是接入方向，具体字段和触发条件以安装版本为准，本轮未逐个启动 CLI 实测：

| 工具 | 接入方向 |
| --- | --- |
| Codex | 在其通知设置中显式选择 `osc9` 或 `bel`；检查通知开关与失焦触发条件。 |
| Claude Code | 配置终端铃声通知通道；铃声可能表示等待关注，不能解释为任务成功。 |
| pi | 使用官方通知扩展的 OSC 777 分支；环境变量可能让扩展选择其他协议。 |
| Kimi Code | 通过安装版本支持的 Stop/Notification hook 发送 BEL/OSC；hook 输出可能被捕获，需要验证写入的是当前 PTY。Unix `/dev/tty` 只适用于存在 controlling TTY 的场景。 |

官方入口：[Codex 通知配置](https://learn.chatgpt.com/docs/config-file/config-advanced#notifications)、[Claude Code 终端配置](https://code.claude.com/docs/en/terminal-config#get-a-terminal-bell-or-notification)、[pi 通知示例](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/examples/extensions/notify.ts)、[Kimi hooks](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html)。

## 设置与复验

标签红点表示桌面端已收到提醒。若看不到横幅，先检查系统通知权限。在 macOS 的「系统设置 → 通知」中选择正在运行的 Qterm GPUI 或 Qterm Dev，开启「允许通知」并勾选「桌面」。两者的授权相互独立。专注模式或「当镜像或共享屏幕时」的静音设置仍可能阻止横幅显示。正文可能显示在系统锁屏上。

自动测试使用临时配置，在系统通知接口前记录目标会话，不会向桌面弹出通知。在有图形桌面的 macOS 或 Linux 上，从 `desktop-gpui/` 执行下列命令。第二项需要先在 `crates/` 构建 `qterm-server`，或将 `QTERM_TEST_BINARY` 指向其绝对路径。

```sh
QTERM_SMOKE_SCENE=notifications cargo run --locked -p qterm-desktop -- --smoke
cargo test --locked -p qterm-desktop --test server real_window -- --ignored --nocapture
```
