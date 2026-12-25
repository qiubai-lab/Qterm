import { expect, it } from "vitest";
import fixture from "../../scripts/fixtures/workspace-actions.json";
import { createTerminalNode, createWorkspaceDocument, type LayoutNode, type SplitDirection, type WorkspaceDocument } from "./model";
import { workspaceReducer } from "./reducer";
import type { DropPosition } from "./layout";
import { workspaceCloseTargets, type WorkspaceCloseSide } from "./workspaceClose";

type Operation =
  | { split: [string, SplitDirection] } | { move: [string, string, DropPosition] }
  | { close: string } | { resize: number } | { connect: string } | { add: boolean }
  | { select: number } | { reorder: [number, number] } | { batch: [number, WorkspaceCloseSide] };

function apply(doc: WorkspaceDocument, action: Operation) {
  const workspaceId = doc.activeWorkspaceId;
  const current = doc.workspaces.find(w => w.id === workspaceId)!;
  const tab = (index: number) => doc.workspaces.find(w => w.name === "工作区-" + index)!.id;
  const blockId = current.activeBlockId;
  if ("split" in action) {
    const [newBlockId, direction] = action.split;
    return workspaceReducer(doc, { type: "splitBlock", workspaceId, blockId, direction, newBlockId, splitId: "split-" + newBlockId });
  }
  if ("move" in action) {
    const [sourceId, targetId, position] = action.move;
    return workspaceReducer(doc, { type: "moveBlock", workspaceId, sourceId, targetId, position });
  }
  if ("resize" in action) {
    if (current.layout.type !== "split") throw new Error("expected split root");
    return workspaceReducer(doc, { type: "resizeSplit", workspaceId, splitId: current.layout.id, ratio: action.resize });
  }
  if ("close" in action) return workspaceReducer(doc, { type: "closeBlock", workspaceId, blockId: action.close });
  if ("connect" in action) {
    const profileId = action.connect;
    const next = workspaceReducer(doc, { type: "setBlockProfile", workspaceId, blockId, profileId });
    return workspaceReducer(next, { type: "recordRecentProfile", profileId });
  }
  if ("add" in action) return workspaceReducer(doc, { type: "addWorkspace" });
  if ("select" in action) return workspaceReducer(doc, { type: "selectWorkspace", workspaceId: tab(action.select) });
  if ("reorder" in action) {
    return workspaceReducer(doc, { type: "reorderWorkspace", workspaceId: tab(action.reorder[0]), targetWorkspaceId: tab(action.reorder[1]) });
  }
  const anchorId = tab(action.batch[0]);
  const workspaceIds = workspaceCloseTargets(doc.workspaces, anchorId, action.batch[1]).map(w => w.id);
  return workspaceReducer(doc, { type: "closeWorkspaces", anchorId, workspaceIds });
}

// Ignore generated UUIDs while checking tree structure, order, ratios and focus.
function shape(node: LayoutNode): unknown {
  return node.type === "split" ? [node.direction, node.ratio, shape(node.first), shape(node.second)] : node.blockId;
}

it("shares layout, focus, recent profile and close semantics with the native reducer", () => {
  let doc = createWorkspaceDocument();
  doc.workspaces[0].layout = createTerminalNode(null, "a");
  doc.workspaces[0].activeBlockId = "a";
  for (const row of fixture) {
    const before = doc;
    doc = apply(doc, row.action as Operation);
    const active = doc.workspaces.find(w => w.id === doc.activeWorkspaceId)!;
    const label = JSON.stringify(row.action);
    if (row.unchanged) expect(doc, label).toEqual(before);
    if (row.layout) expect(shape(active.layout), label).toEqual(row.layout);
    if (row.focus) expect(active.activeBlockId, label).toBe(row.focus);
    if (row.recent) expect(doc.recentProfileIds, label).toEqual(row.recent);
    if (row.active) expect(active.name, label).toEqual("工作区-" + row.active);
    if (row.tabs) expect(doc.workspaces.map(w => w.name), label).toEqual(row.tabs.map(i => "工作区-" + i));
  }
});
