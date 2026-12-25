export type TransferEvent =
  | { type: "started"; totalBytes: number }
  | { type: "progress"; transferredBytes: number; totalBytes: number; message?: string }
  | { type: "handedOff" }
  | { type: "completed" }
  | { type: "cancelled" }
  | { type: "failed"; message: string };

export type SelectUploadFile = () => Promise<string | null>;
export type SelectUploadFiles = () => Promise<string[]>;
export type SelectUploadFolder = () => Promise<string | null>;
export type SelectDownloadPath = (name?: string) => Promise<string | null>;
export type SelectDownloadDirectory = (name: string) => Promise<string | null>;
export type UploadFile = (sessionId: string, localPath: string, remotePath: string, onEvent: (event: TransferEvent) => void) => Promise<string>;
export type DownloadFile = (sessionId: string, remotePath: string, localPath: string, onEvent: (event: TransferEvent) => void) => Promise<string>;
export type UploadDroppedEntries = (sessionId: string, localPaths: string[], remoteDirectory: string, onEvent: (event: TransferEvent) => void) => Promise<string>;
export type UploadSelectedEntries = (sessionId: string, localPaths: string[], remoteDirectory: string, onEvent: (event: TransferEvent) => void) => Promise<string>;
export type DownloadDirectory = (sessionId: string, remotePath: string, localPath: string, onEvent: (event: TransferEvent) => void) => Promise<string>;
export type CancelTransfer = (sessionId: string, transferId: string) => Promise<void>;
