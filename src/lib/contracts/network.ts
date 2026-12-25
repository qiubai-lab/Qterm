import type { SessionConnectInput, SessionEvent } from "./sessions";

interface NetworkRuleBase {
  id: string;
  profileId: string;
  name: string;
  bindHost: string;
  bindPort: number;
  exposed: boolean;
}
export type NetworkRule = NetworkRuleBase & {
  type: "local" | "remote";
  targetHost: string;
  targetPort: number;
} | NetworkRuleBase & {
  type: "socks5";
};
export type NetworkRuleInput = {
  type: "local" | "remote";
  profileId: string;
  name: string;
  bindHost: string;
  bindPort: number;
  targetHost: string;
  targetPort: number;
} | {
  type: "socks5";
  profileId: string;
  name: string;
  bindHost: string;
  bindPort: number;
};
export type NetworkRuleRuntimeState = "stopped" | "starting" | "running" | "stopping" | "failed";

export type ListNetworkRules = (profileId?: string) => Promise<NetworkRule[]>;
export type CreateNetworkRule = (input: NetworkRuleInput) => Promise<NetworkRule>;
export type UpdateNetworkRule = (id: string, input: NetworkRuleInput) => Promise<NetworkRule>;
export type DeleteNetworkRule = (id: string) => Promise<void>;
export type ConnectNetworkSession = (input: SessionConnectInput, onEvent: (event: SessionEvent) => void) => Promise<string>;
export type StartNetworkRule = (sessionId: string, ruleId: string) => Promise<void>;
export type StopNetworkRule = (sessionId: string, ruleId: string) => Promise<void>;
