import type { SessionConnectInput, SessionEvent } from "./sessions";

export interface FileEntry {
  name: string;
  path: string;
  isDirectory: boolean;
  isSymlink: boolean;
  size: number;
  modifiedAt: number | null;
  permissionMode: number | null;
}

export interface FileDocument {
  content: string;
  revision: string;
  modifiedAt: number | null;
  size: number;
}

export interface DirectoryListing {
  path: string;
  entries: FileEntry[];
}

export interface LocalRoot {
  name: string;
  path: string;
}

export type ListLocalDirectory = (path: string) => Promise<DirectoryListing>;
export type ListLocalRoots = () => Promise<LocalRoot[]>;
export type ListRemoteDirectory = (sessionId: string, path: string) => Promise<DirectoryListing>;
export type ReadTextFile = (sessionId: string | null, path: string) => Promise<FileDocument>;
export type ReadBinaryFile = (sessionId: string | null, path: string) => Promise<ArrayBuffer>;
export type WriteTextFile = (sessionId: string | null, path: string, content: string, expectedRevision: string) => Promise<FileDocument>;
export type CopyFile = (sessionId: string | null, path: string, targetName: string) => Promise<void>;
export type CreateEntry = (sessionId: string | null, directory: string, name: string, isDirectory: boolean) => Promise<void>;
export type RenameEntry = (sessionId: string | null, path: string, targetName: string) => Promise<void>;
export type DeleteEntry = (sessionId: string | null, path: string) => Promise<void>;
export type ConnectFileSession = (input: SessionConnectInput, onEvent: (event: SessionEvent) => void) => Promise<string>;
