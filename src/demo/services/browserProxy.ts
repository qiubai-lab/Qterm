import type * as Contract from "../../lib/contracts/browserProxy";
export const listProxyBrowsers: Contract.ListProxyBrowsers = async () => [];
export const launchProxyBrowser: Contract.LaunchProxyBrowser = async () => { throw new Error("演示环境不会启动代理浏览器，也没有建立真实隧道。"); };

export type * from "../../lib/contracts/browserProxy";
