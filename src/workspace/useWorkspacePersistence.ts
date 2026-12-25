import { useWorkbenchActive } from "./workbenchActivity";
import { useCallback, useEffect, useState, type Dispatch } from "react";

import { listProfileGroups, listProfiles, type ConnectionProfile, type ProfileGroup } from "@qterm/services/profiles";
import { loadWorkspaces } from "@qterm/services/workspaces";
import type { WorkspaceAction } from "./reducer";
import { workspaceErrorMessage } from "./workspaceRuntime";

export function useWorkspacePersistence(dispatch: Dispatch<WorkspaceAction>) {
  const active = useWorkbenchActive();
  const [hydrated, setHydrated] = useState(false);
  const [profiles, setProfiles] = useState<ConnectionProfile[]>([]);
  const [profileGroups, setProfileGroups] = useState<ProfileGroup[]>([]);
  const [storageNotice, setStorageNotice] = useState("");
  const refreshProfiles = useCallback(async () => {
    if (!active) return;
    const [items, groups] = await Promise.all([listProfiles(), listProfileGroups()]);
    setProfiles(items);
    setProfileGroups(groups);
  }, [active]);

  useEffect(() => {
    if (!active || hydrated) return;
    let live = true;
    void Promise.all([loadWorkspaces(), listProfiles(), listProfileGroups()]).then(
      ([stored, items, groups]) => {
        if (!live) return;
        if (stored) dispatch({ type: "hydrate", document: stored });
        setProfiles(items);
        setProfileGroups(groups);
        setHydrated(true);
      },
      (error: unknown) => {
        if (!live) return;
        setStorageNotice(`无法读取演示工作区：${workspaceErrorMessage(error)}`);
        setHydrated(true);
      },
    );
    return () => { live = false; };
  }, [active, hydrated, dispatch]);

  const dismissStorageNotice = useCallback(() => setStorageNotice(""), []);

  return {
    hydrated,
    profiles,
    profileGroups,
    refreshProfiles,
    storageNotice,
    setStorageNotice,
    dismissStorageNotice,
  };
}
