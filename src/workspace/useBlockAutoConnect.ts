import { useWorkbenchActive } from "./workbenchActivity";
import { useEffect, type RefObject } from "react";
import type { ConnectionProfile } from "@qterm/services/profiles";

type Owner = "files" | "git" | "terminal";
export function useBlockAutoConnect(owner: Owner, profile: ConnectionProfile | undefined, status: string, blockId: string, requestedRef: RefObject<string | null>, connect: (kind: Owner, block: string, profile: ConnectionProfile) => void) {
  const enabled = useWorkbenchActive();
  useEffect(() => {
    if (!enabled || !profile || status !== "closed" || requestedRef.current === profile.id) return;
    requestedRef.current = profile.id;
    connect(owner, blockId, profile);
  }, [enabled, owner, blockId, connect, profile, requestedRef, status]);
}
