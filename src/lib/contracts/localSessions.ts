export type LocalSessionEvent =
  | { type: "stateChanged"; state: "connected" | "closed" | "connecting"; message?: string };

export interface LocalTerminalCapabilities {
  windowsPty: {
    backend: "conpty";
    buildNumber: number;
  } | null;
}

export interface LocalSessionConnection {
  sessionId: string;
  cwd: string;
}

export type LocalTerminalClipboardPaste =
  | { kind: "empty" }
  | { kind: "text"; text: string }
  | { kind: "paths"; text: string; displayName: string; itemCount: number };

export type GetLocalTerminalCapabilities = () => Promise<LocalTerminalCapabilities>;
export type PrepareLocalTerminalClipboardPaste = () => Promise<LocalTerminalClipboardPaste>;
export type ConnectLocalSession = (columns: number, rows: number, onEvent: (event: LocalSessionEvent) => void, onTerminalData: (data: Uint8Array, consumed?: () => void) => void, osc7Enabled: boolean, initialDirectory?: string) => Promise<LocalSessionConnection>;
export type WriteLocalSession = (sessionId: string, data: Uint8Array) => Promise<void>;
export type ResizeLocalSession = (sessionId: string, columns: number, rows: number) => Promise<void>;
export type CloseLocalSession = (sessionId: string) => Promise<void>;
