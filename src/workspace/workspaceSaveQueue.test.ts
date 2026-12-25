import { expect, it, vi } from "vitest";
import { createWorkspaceSaveQueue } from "./workspaceSaveQueue";
import { createWorkspaceDocument } from "./model";

it("orders layout writes and retains legacy nodes without opening them", async () => {
  let release!: () => void;
  const blocked = new Promise<void>(resolve => { release = resolve; });
  const write = vi.fn().mockReturnValueOnce(blocked).mockResolvedValue(undefined);
  const save = createWorkspaceSaveQueue(write);
  const doc = createWorkspaceDocument();
  doc.workspaces[0].layout = { type: "web", blockId: doc.workspaces[0].activeBlockId, profileId: null };
  const first = save(doc);
  await Promise.resolve();
  const next = {...doc, recentProfileIds: ["new"]};
  const last = save(next);
  expect(write).toHaveBeenCalledTimes(1);
  release();
  await Promise.all([first, last]);
  expect(write.mock.calls).toEqual([[doc], [next]]);
  expect(save.confirmed(next)).toBe(true);
});

it("preserves the last confirmed document when a write fails and permits retry", async () => {
  const write = vi.fn().mockRejectedValueOnce(new Error("disk")).mockResolvedValue(undefined);
  const save = createWorkspaceSaveQueue(write), doc = createWorkspaceDocument();
  const previous = createWorkspaceDocument();
  save.restored(previous);
  await expect(save(doc)).rejects.toThrow("disk");
  expect(save.confirmed(previous)).toBe(true);
  await save(doc);
  expect(save.confirmed(doc)).toBe(true);
});
