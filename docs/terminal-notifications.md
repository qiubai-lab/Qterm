# 实验性终端通知

## GPUI 原生桌面

在「系统设置 → 高级 → 终端通知」中，单独开关通知与未读提示、系统通知正文。`device/notifications.json` 控制总开关，`device/notification-content.json` 控制正文。设置在本设备的所有环境中生效。新配置的总开关默认开启，正文默认隐藏，使用已有配置时保留明确保存的选项。文件损坏或包含未知版本时，关闭对应选项并保留文件。关掉总开关会丢弃未完成的通知、清空未读提示。关闭后再开启，旧通知不会重新发送。

系统仅在应用失焦时收到通知。聚焦的终端不显示未读，工作区锁定时不投递。平台权限拒绝或系统免打扰可能影响实际展示。正文可能显示在系统锁屏上。

## 协议

支持 BEL (`0x07`)、OSC 9 文本、OSC 777 `notify;title;body`。OSC 可以使用 BEL 或 ST 结束。控制串支持 ESC 形式和 UTF-8 编码的 C1 形式，终止 OSC 的 BEL 会随控制串一起消费。OSC 9 数字子命令（包括进度条）不会触发通知。OSC 7 只表示目录；OSC 99 暂不支持。DCS/APC/PM/SOS 内的 BEL 不视为独立提醒，tmux 的封装透传不在首版保证范围。

缓冲回放不补发通知，实时通知会过滤控制字符。连续重复提醒可能受到限流。

## 快速验证

在单独测试终端执行下列任一命令，然后在 5 秒内切换到其他工作区查看未读，或切换到其他应用检查系统展示：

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

在临时配置中分别测试失焦、切换工作区、锁定与关闭通知。检查正文开启前后的展示差异。若有未读但看不到系统提醒，请检查系统通知权限和免打扰设置，并用实际安装包复验。原生解析和分发测试分别由 `make check-server` 和 `make check-gpui` 覆盖。
