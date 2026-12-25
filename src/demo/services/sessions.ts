import type * as Contract from "../../lib/contracts/sessions";
import { closeDemoSession, getDemoSession, openDemoSession } from "../sessionRegistry";
import { readText } from "./textClipboard";
import { closeFeatureSession } from "../featureSessions";

export const connectSession: Contract.ConnectSession = async (input, onEvent, onData) =>
  openDemoSession(input.terminalSize.columns, input.terminalSize.rows, onData, onEvent, input.profileId, input.initialDirectory).sessionId;
export const writeSession: Contract.WriteSession = async (id, data) => { getDemoSession(id).write(data); };
export const resizeSession: Contract.ResizeSession = async (id, columns, rows) => { getDemoSession(id).resize(columns, rows); };
export const closeSession: Contract.CloseSession = async id => { if (!closeFeatureSession(id)) closeDemoSession(id); };
export const acceptHostKey: Contract.AcceptHostKey = async () => { throw new Error("演示环境不执行真实主机信任操作。"); };
export const rejectHostKey: Contract.RejectHostKey = closeSession;
export const startTerminalClipboardStaging: Contract.StartTerminalClipboardStaging = async (_id, _onEvent, input) => {
  const text = input?.text ?? await readText();
  return text ? { kind: "text", text } : { kind: "empty" };
};
export const cancelTerminalClipboardStaging: Contract.CancelTerminalClipboardStaging = async () => undefined;

export const forgetHostKey: Contract.ForgetHostKey = async () => { throw new Error("演示环境不保存主机密钥"); };

export type * from "../../lib/contracts/sessions";
