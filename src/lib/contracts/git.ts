import type { SessionConnectInput, SessionEvent } from "./sessions";

export interface GitHead {
  name: string | null;
  oid: string | null;
  detached: boolean;
  unborn: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
}
export type GitConflictKind = "bothModified" | "bothAdded" | "currentDeleted" | "incomingDeleted" | "bothDeleted" | "other";
export type GitConflictContentKind = "missing" | "text" | "binary" | "unsupported";
export interface GitSubmoduleChange {
  commitChanged: boolean;
  trackedModified: boolean;
  untrackedContent: boolean;
}
export type GitSubmoduleIssue = "missingConfiguration" | "missingGitlink" | "duplicatePath" | "invalidPath" | "unreadable";
export interface GitSubmodule {
  name: string;
  path: string;
  recordedOid: string | null;
  currentOid: string | null;
  initialized: boolean;
  commitChanged: boolean;
  trackedModified: boolean;
  untrackedContent: boolean;
  conflict: boolean;
  issue: GitSubmoduleIssue | null;
}
export interface GitChange {
  path: string;
  originalPath: string | null;
  status: string;
  staged: boolean;
  conflict: boolean;
  conflictKind?: GitConflictKind | null;
  submodule?: GitSubmoduleChange | null;
}
export interface GitBranch {
  refName: string;
  name: string;
  kind: "local" | "remote";
  oid: string;
  current: boolean;
  upstream: string | null;
  upstreamRef: string | null;
}
export interface GitCommit {
  oid: string;
  parents: string[];
  decorations: string[];
  subject: string;
  body: string;
  author: string;
  timestamp: number;
}
export interface GitCommitFile {
  path: string;
  originalPath: string | null;
  status: string;
}
export interface GitCommitFileDiff {
  commitOid: string;
  parentOid: string | null;
  path: string;
  originalPath: string | null;
  status: string;
  before: GitConflictVersion;
  after: GitConflictVersion;
}
export interface GitDirectoryEntry {
  name: string;
  path: string;
  isSymlink: boolean;
  modifiedAt: number | null;
  permissionMode: number | null;
}
export interface GitDirectoryListing {
  path: string;
  entries: GitDirectoryEntry[];
}
export interface GitSnapshot {
  repositoryPath: string;
  repositoryName: string;
  head: GitHead;
  changes: GitChange[];
  submodules?: GitSubmodule[];
  branches: GitBranch[];
  remotes: string[];
  commits: GitCommit[];
  mergeInProgress: boolean;
  mergeHeadOid?: string | null;
}
export interface GitConflictVersion {
  kind: GitConflictContentKind;
  content: string | null;
  size: number;
  mode: number | null;
}
export type GitDiffScope = "staged" | "unstaged";
export type GitDiffSource = "head" | "index" | "worktree";
export interface GitChangeDiff {
  path: string;
  originalPath: string | null;
  status: string;
  scope: GitDiffScope;
  beforeSource: GitDiffSource;
  afterSource: GitDiffSource;
  before: GitConflictVersion;
  after: GitConflictVersion;
}
export interface GitConflictResult extends GitConflictVersion {
  revision: string;
}
export interface GitConflictDetail {
  path: string;
  kind: GitConflictKind;
  base: GitConflictVersion;
  current: GitConflictVersion;
  incoming: GitConflictVersion;
  result: GitConflictResult;
  editable: boolean;
  unsupportedReason: string | null;
}
export type GitConflictResolution = {
  type: "saveText";
  content: string;
  expectedRevision: string;
} | {
  type: "useCurrent";
} | {
  type: "useIncoming";
} | {
  type: "delete";
} | {
  type: "markResolved";
};
export type RemoteGitAction = {
  type: "snapshot";
  path: string;
} | {
  type: "initialize";
  path: string;
} | {
  type: "stage";
  repository: string;
  paths: string[];
} | {
  type: "stageAll";
  repository: string;
} | {
  type: "unstage";
  repository: string;
  paths: string[];
} | {
  type: "unstageAll";
  repository: string;
} | {
  type: "discard";
  repository: string;
  paths: string[];
} | {
  type: "commit";
  repository: string;
  message: string;
} | {
  type: "createBranch";
  repository: string;
  name: string;
} | {
  type: "createBranchFrom";
  repository: string;
  name: string;
  sourceRef: string;
} | {
  type: "createBranchFromCommit";
  repository: string;
  name: string;
  oid: string;
} | {
  type: "renameBranch";
  repository: string;
  refName: string;
  newName: string;
} | {
  type: "deleteBranch";
  repository: string;
  refName: string;
} | {
  type: "switchBranch";
  repository: string;
  name: string;
} | {
  type: "fetch";
  repository: string;
} | {
  type: "pull";
  repository: string;
} | {
  type: "push";
  repository: string;
  remote?: string | null;
} | {
  type: "trackRemoteBranch";
  repository: string;
  refName: string;
} | {
  type: "mergeBranch";
  repository: string;
  sourceRef: string;
} | {
  type: "continueMerge";
  repository: string;
} | {
  type: "abortMerge";
  repository: string;
} | {
  type: "initializeSubmodule";
  repository: string;
  path: string;
} | {
  type: "checkoutSubmodule";
  repository: string;
  path: string;
};

export type GitAvailable = () => Promise<boolean>;
export type SelectGitRepositoryDirectory = (initialPath?: string | null) => Promise<string | null>;
export type LoadGitSnapshot = (path: string) => Promise<GitSnapshot>;
export type FetchGitRepository = (repository: string) => Promise<GitSnapshot>;
export type PullGitRepository = (repository: string) => Promise<GitSnapshot>;
export type PushGitRepository = (repository: string, remote?: string | null) => Promise<GitSnapshot>;
export type InitializeGitRepository = (path: string) => Promise<GitSnapshot>;
export type StageGitPaths = (repository: string, paths: string[]) => Promise<GitSnapshot>;
export type InitializeGitSubmodule = (repository: string, path: string) => Promise<GitSnapshot>;
export type CheckoutGitSubmodule = (repository: string, path: string) => Promise<GitSnapshot>;
export type StageAllGitChanges = (repository: string) => Promise<GitSnapshot>;
export type UnstageGitPaths = (repository: string, paths: string[]) => Promise<GitSnapshot>;
export type UnstageAllGitChanges = (repository: string) => Promise<GitSnapshot>;
export type DiscardGitPaths = (repository: string, paths: string[]) => Promise<GitSnapshot>;
export type CommitGitChanges = (repository: string, message: string) => Promise<GitSnapshot>;
export type LoadGitCommitFiles = (repository: string, oid: string) => Promise<GitCommitFile[]>;
export type LoadGitCommitFileDiff = (repository: string, oid: string, path: string) => Promise<GitCommitFileDiff>;
export type LoadGitConflictDetail = (repository: string, path: string) => Promise<GitConflictDetail>;
export type LoadGitChangeDiff = (repository: string, path: string, staged: boolean) => Promise<GitChangeDiff>;
export type ResolveGitConflict = (repository: string, path: string, resolution: GitConflictResolution) => Promise<GitSnapshot>;
export type CreateGitBranch = (repository: string, name: string) => Promise<GitSnapshot>;
export type CreateGitBranchFrom = (repository: string, name: string, sourceRef: string) => Promise<GitSnapshot>;
export type CreateGitBranchFromCommit = (repository: string, name: string, oid: string) => Promise<GitSnapshot>;
export type RenameGitBranch = (repository: string, refName: string, newName: string) => Promise<GitSnapshot>;
export type DeleteGitBranch = (repository: string, refName: string) => Promise<GitSnapshot>;
export type SwitchGitBranch = (repository: string, name: string) => Promise<GitSnapshot>;
export type TrackGitRemoteBranch = (repository: string, refName: string) => Promise<GitSnapshot>;
export type MergeGitBranch = (repository: string, sourceRef: string) => Promise<GitSnapshot>;
export type ContinueGitMerge = (repository: string) => Promise<GitSnapshot>;
export type AbortGitMerge = (repository: string) => Promise<GitSnapshot>;
export type ConnectGitSession = (input: SessionConnectInput, onEvent: (event: SessionEvent) => void) => Promise<string>;
export type ExecuteRemoteGit = (sessionId: string, profileId: string, action: RemoteGitAction) => Promise<GitSnapshot>;
export type LoadRemoteGitCommitFiles = (sessionId: string, profileId: string, repository: string, oid: string) => Promise<GitCommitFile[]>;
export type LoadRemoteGitCommitFileDiff = (sessionId: string, profileId: string, repository: string, oid: string, path: string) => Promise<GitCommitFileDiff>;
export type LoadRemoteGitConflictDetail = (sessionId: string, profileId: string, repository: string, path: string) => Promise<GitConflictDetail>;
export type LoadRemoteGitChangeDiff = (sessionId: string, profileId: string, repository: string, path: string, staged: boolean) => Promise<GitChangeDiff>;
export type ResolveRemoteGitConflict = (sessionId: string, profileId: string, repository: string, path: string, resolution: GitConflictResolution) => Promise<GitSnapshot>;
export type ListRemoteGitDirectory = (sessionId: string, profileId: string, path: string) => Promise<GitDirectoryListing>;
export type GitError = (error: unknown) => { code: string; message: string };
