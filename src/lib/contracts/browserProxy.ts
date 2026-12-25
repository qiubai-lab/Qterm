export type ProxyBrowserId = "chrome" | "edge";
export type ProxyBrowserAvailability = {
  id: ProxyBrowserId;
  name: string;
  installed: boolean;
  supported: boolean;
};

export type ListProxyBrowsers = () => Promise<ProxyBrowserAvailability[]>;
export type LaunchProxyBrowser = (ruleId: string, browser: ProxyBrowserId, proxyLocalAddresses: boolean) => Promise<void>;
