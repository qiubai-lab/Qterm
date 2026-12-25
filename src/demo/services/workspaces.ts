import type * as Contract from "../../lib/contracts/workspaces";
import { createWorkspaceDocument } from "../../workspace/model";
import { DEMO_HOME } from "../fixtures";

export const loadWorkspaces: Contract.LoadWorkspaces = async () => {
  const document = createWorkspaceDocument();
  const workspace = document.workspaces[0];
  workspace.name = "产品体验";
  const terminal = workspace.layout;
  if (terminal.type === "terminal") {
    terminal.restoreDirectory = DEMO_HOME;
    if (new URLSearchParams(location.search).get("scene") !== "local") terminal.profileId = "demo-development";
  }
  return document;
};

export type * from "../../lib/contracts/workspaces";
