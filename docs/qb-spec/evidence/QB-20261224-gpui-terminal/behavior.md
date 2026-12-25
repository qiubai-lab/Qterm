# P0 行为对照与回归入口

基线为 `f4a755e56b7e50e8dbf1757a61d1514a2dc513d5`。当前实现使用同一个项目目录内的独立 Rust 工作区。界面变化见[窗口对照](gallery.md)，测试环境与发布限制见[验收记录](README.md)。

## 需要保留的行为

| 用户操作 | 旧版依据 | 原生检查 | 判断依据 |
| --- | --- | --- | --- |
| 按键、粘贴、命令输出穿插 | `src/terminal/terminalInputScheduler.test.ts` | [输入队列](../../../../desktop-gpui/runtime/src/session/input.rs)及真实终端测试 | 为尚未完成的粘贴预留位置，后续输入不能超车。取消后继续，关闭后旧任务不得写入新终端 |
| 清屏、回滚、检索、复制 | `TerminalPanel.test.tsx`、`terminalSearch.ts` | [协议对照](../../../../crates/qterm-terminal/tests/compatibility.rs)与 [GPUI 窗口](../../../../desktop-gpui/app/src/smoke.rs) | 选择、宽字符、折行和检索按网格坐标。已有选区时复制，普通 Ctrl+C 仍能中断程序 |
| 反复调尺寸 | `terminalLayout.conpty.test.ts` | [ConPTY](../../../../crates/qterm-terminal/src/conpty.rs)和 [resize](../../../../desktop-gpui/app/src/smoke/resize.rs) | 相同内容是合法输出。缩放不能靠删重复行修复。上层保持 120 ms 停稳策略，排空已收数据后调整网格，再通知系统 |
| SSH 密钥确认 | 旧桌面连接进度、`qterm-core` 的主机信任用例 | [真实 OpenSSH](../../../../desktop-gpui/runtime/tests/openssh.rs)与 [AsyncSSH](../../../../desktop-gpui/runtime/tests/ssh.rs) | 按节点验证，拒绝或换钥不能取得可写 Shell。过期确认、已关闭会话和其他环境的回调无效 |
| 服务端断开和重连 | `src/server/sessionTransport.ts` | [实际客户端](../../../../crates/qterm-client/tests/live.rs)、[终端传输](../../../../crates/qterm-client/src/terminal.rs)、[双环境窗口](../../../../desktop-gpui/app/tests/server.rs) | 区分断开和主动停止。恢复期分段确认已消费的字节，完成后才能写入。过期 owner 无权操作，重启后不伪造旧进程 |
| 改变分屏、标签顺序或批量关闭 | `src/workspace/reducer.test.ts` | [共享 31 步](../../../../scripts/fixtures/workspace-actions.json)、[TS](../../../../src/workspace/nativeParity.test.ts)、[Rust](../../../../desktop-gpui/app/src/workspace/parity.rs) | 两端分别执行相同操作，校验树、比例、活动面板、最近连接和标签顺序。比较结构时忽略随机生成的分割 ID |
| 编辑、保存、退出 | `schemaVersion: 10` 及现有仓储 | [迁移测试](../../../../scripts/test-gpui-migration.py)、[保存队列](../../../../desktop-gpui/app/src/workspace/save.rs)、[退出流程](../../../../desktop-gpui/app/src/smoke/closing.rs) | 写失败时显式报告并可重试，保护脏编辑和未同步草稿，旧写入不能清除新错误。关窗前等待可保存任务 |

## 解析器差异与已知边界

- [xterm 6 夹具](../../../../crates/qterm-terminal/tests/fixtures/xterm-6.json)覆盖分片 UTF-8、编辑、备用屏、恢复、模式、颜色、折行、滚动、滚动区、目录和缩放。以协议可观察结果为准。DOM 焦点、xterm 的私有缓冲结构、选择绘制及浏览器字体回退均不作为共享 API。
- 服务端的 Rust 画面进程负责离线状态和对程序的应答。Viewer 不能代替服务端重复应答。恢复时不得重放剪贴板写入、通知、链接确认或命令。查询系统剪贴板不获授权。OSC 52 保留空目标或 `c`，拒绝不规范编码、无效 UTF-8 与超过 1 MiB 的解码内容。
- 旧版 Windows 连续缩小和放大时可能重绘滚动历史。GPUI 实测还发现扩大可见高度或合并软折行后，旧历史会被从顶部到来的重画覆盖。本机 Windows 主屏单独处理视口，远端 SSH 和 Unix 使用普通重排。没有将可见范围以外的历史传给 ConPTY。详见[回归说明](../../../conpty-resize-testing.md)。
- 终端的原生命中测试、中文预编辑接口与候选框定位没有覆盖各平台的真实输入法组合。原生文件编辑器提供选区、粘贴、查找、撤销和有限语法着色，未承诺 CodeMirror 全部编辑扩展。
- 服务地址是 API 来源。删除独立浏览器工作台与内嵌网页属于有意的产品变化。旧文档的 `web` 叶子只提供关闭入口。旧的浏览缓存不被加载或清理。浏览器缓存页面仍可能向 API 发起请求，部署时应清除旧静态映射。
