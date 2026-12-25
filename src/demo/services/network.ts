import type * as Contract from "../../lib/contracts/network";
import { featureTarget, openFeatureSession } from "../featureSessions";
import { demoProfiles } from "../fixtures";
import { createDemoNetworkRules } from "../networkFixtures";
const rules = new Map<string, Contract.NetworkRule>(createDemoNetworkRules().map(rule => [rule.id, rule]));
function validate(input: Contract.NetworkRuleInput) {
  if (!demoProfiles.some(profile => profile.id === input.profileId)) throw new Error("请选择虚构演示连接。");
  if (!input.name.trim() || !input.bindHost.trim() || !Number.isInteger(input.bindPort) || input.bindPort < 1 || input.bindPort > 65535) throw new Error("请填写有效规则名称、监听地址和端口。");
  if (input.type !== "socks5" && (!input.targetHost.trim() || !Number.isInteger(input.targetPort) || input.targetPort < 1 || input.targetPort > 65535)) throw new Error("请填写有效目标地址和端口。");
}
export const listNetworkRules: Contract.ListNetworkRules = async profileId => [...rules.values()].filter(rule => !profileId || rule.profileId === profileId).map(rule => ({ ...rule }));
export const createNetworkRule: Contract.CreateNetworkRule = async input => { validate(input); const rule = { ...input, id: crypto.randomUUID(), exposed: !["localhost", "127.0.0.1", "::1"].includes(input.bindHost) }; rules.set(rule.id, rule); return { ...rule }; };
export const updateNetworkRule: Contract.UpdateNetworkRule = async (id, input) => { validate(input); if (!rules.has(id)) throw new Error("规则已移除。"); const rule = { ...input, id, exposed: !["localhost", "127.0.0.1", "::1"].includes(input.bindHost) }; rules.set(id, rule); return { ...rule }; };
export const deleteNetworkRule: Contract.DeleteNetworkRule = async id => { rules.delete(id); };
export const connectNetworkSession: Contract.ConnectNetworkSession = async (input, event) => openFeatureSession("network", input.profileId, event);
export const startNetworkRule: Contract.StartNetworkRule = async (sessionId, ruleId) => {
  const profileId = featureTarget(sessionId, "network");
  if (rules.get(ruleId)?.profileId !== profileId) throw new Error("规则与当前演示连接不匹配。");
};
export const stopNetworkRule: Contract.StopNetworkRule = async (sessionId, ruleId) => { featureTarget(sessionId, "network"); if (rules.get(ruleId)?.profileId !== featureTarget(sessionId, "network")) throw new Error("规则与当前演示连接不匹配。"); };
export function resetDemoNetwork() { rules.clear(); for (const rule of createDemoNetworkRules()) rules.set(rule.id, rule); }

export type * from "../../lib/contracts/network";
