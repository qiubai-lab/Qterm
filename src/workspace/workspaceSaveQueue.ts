import type { WorkspaceDocument } from "./model";

/** Capture the snapshot when enqueued; never allow an older save to finish last. */
export function createWorkspaceSaveQueue(saveWorkspace: (document: WorkspaceDocument) => Promise<unknown>) {
  let confirmed: WorkspaceDocument | null = null;
  let latest: WorkspaceDocument | null = null;
  let queued: Promise<void> | null = null;
  let tail = Promise.resolve();
  const enqueue = (document: WorkspaceDocument) => {
    latest = document;
    if (queued) return queued;
    queued = tail.then(async () => {
      const snapshot = latest!;
      latest = null;
      queued = null;
      await saveWorkspace(snapshot);
      confirmed = snapshot;
    });
    tail = queued.catch(() => undefined);
    return queued;
  };
  return Object.assign(enqueue, {
    restored(document: WorkspaceDocument | null) { confirmed = document; },
    confirmed: (document: WorkspaceDocument) => document === confirmed,
  });
}
