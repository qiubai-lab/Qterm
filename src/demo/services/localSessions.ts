import type * as Contract from "../../lib/contracts/localSessions";
import { closeDemoSession, getDemoSession, openDemoSession } from "../sessionRegistry";
import { readText } from "./textClipboard";

export const getLocalTerminalCapabilities: Contract.GetLocalTerminalCapabilities = async () => ({ windowsPty: null });
export const prepareLocalTerminalClipboardPaste: Contract.PrepareLocalTerminalClipboardPaste = async () => {
  const text = await readText();
  return text ? { kind: "text", text } : { kind: "empty" };
};
export const connectLocalSession: Contract.ConnectLocalSession = async (columns, rows, onEvent, onData, _osc7, cwd) =>
  openDemoSession(columns, rows, onData, event => {
    if (event.type === "stateChanged" && (event.state === "connected" || event.state === "closed")) onEvent({ type: "stateChanged", state: event.state });
  }, undefined, cwd);
export const writeLocalSession: Contract.WriteLocalSession = async (id, data) => { getDemoSession(id).write(data); };
export const resizeLocalSession: Contract.ResizeLocalSession = async (id, columns, rows) => { getDemoSession(id).resize(columns, rows); };
export const closeLocalSession: Contract.CloseLocalSession = async id => { closeDemoSession(id); };

export type * from "../../lib/contracts/localSessions";
