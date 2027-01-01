# 官网与浏览器演示

[在线演示](https://qiubai-lab.github.io/Qterm/demo/)使用虚构的本地和远程环境。所有会话、文件、Git 变更与转发规则都在页面内存中，刷新后重置。演示不接受真实服务器配置，不执行系统命令、上传文件或建立隧道。实际工作请使用 [GPUI 桌面](../desktop-gpui/README.md)。

## 本地运行

在仓库根目录运行 `pnpm install --frozen-lockfile` 和 `pnpm dev:demo`。开发服务器同时提供[主页](http://localhost:1422/Qterm/)、[默认远程场景](http://localhost:1422/Qterm/demo/)和[本地场景](http://localhost:1422/Qterm/demo/?scene=local)。`pnpm dev` 启动同一个站点。

```sh
pnpm test:demo
pnpm build:site
pnpm check:site
pnpm preview:site
```

生产预览默认位于 `http://localhost:4173/Qterm/`。`pnpm check` 覆盖完整前端测试及站点构建检查。站点只输出 `dist-site/`。

## 当前体验范围

- 工作区支持分屏、目标切换、搜索、主题和可跳过的使用引导。引导每次刷新重新展示，页底可重新开始。
- 模拟终端支持 `help`、`ls`、`cd`、`cat`、`git status`、`git log`、`npm run build` 和 `tail -f logs/app.log` 等命令，可用 Ctrl+C 停止连续输出。图片导出使用浏览器下载或剪贴板权限。
- 文件面板可浏览预置文件、搜索、编辑与保存。Git 面板可查看同一目标的文件变更、暂存和模拟提交。不同目标的数据相互隔离。
- 网络面板可编辑并模拟启停本地、远程和 SOCKS5 规则。显示的地址仅用于演示。凭证库、真实文件传输、远程同步和冲突处理等操作未开放。

## 代码边界

静态介绍页位于 `site/`，只加载样式、图片和交互增强脚本。`site/demo/index.html` 单独加载 `src/demo/main.tsx`。React、xterm.js、CodeMirror 仅服务浏览器体验。原生桌面和服务程序独立编译。

`src/lib/contracts/` 定义前端类型。TypeScript、Vite 和 Vitest 将 `@qterm/services/*` 解析到 `src/demo/services/`。新增能力时应先补模拟数据、错误处理、清理逻辑和测试。`src/demo/demoProject.ts` 管理文件与 Git 状态，`sessionRegistry.ts` 与 `terminalSession.ts` 管理终端会话，`featureSessions.ts` 管理其他面板的连接。

`vite.site.config.ts` 阻止引入旧桌面运行时。`scripts/check-site.mjs` 检查已构建页面、站点资源、语言关联、链接、SEO、必要面板和原生服务标记。

## GitHub Pages 发布

[站点工作流](../.github/workflows/site.yml)对 `main` 推送和指向 `main` 的 PR 只验证相关改动。发布时在 Actions 中手动运行 **Product site** 并选择 `main`，或执行 `gh workflow run site.yml --ref main`。验证通过后才会上传站点并部署到 Pages。仓库需将 Pages 来源设为 GitHub Actions。域名、子路径和回退操作见[站点维护](site-seo.md)。

## 人工验收

在 1280×720、760×700 和 390×844 视口下分别打开并刷新两个演示场景。检查引导、命令、Ctrl+C、分屏、切换目标、文件保存与 Git 联动、网络模拟、三套主题、键盘导航和窗口缩放。确认刷新恢复初始状态，页面无原生依赖错误。截图来源见[采集说明](../site/public/screenshots/README.md)。
