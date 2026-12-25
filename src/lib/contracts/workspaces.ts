import type { WorkspaceDocument } from "../../workspace/model";

export type LoadWorkspaces = () => Promise<WorkspaceDocument | null>;
