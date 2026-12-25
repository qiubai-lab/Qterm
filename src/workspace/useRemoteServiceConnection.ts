import { useCallback } from "react";
import type { ConnectionProfile } from "@qterm/services/profiles";
import { closeSession, type SessionAuth, type SessionConnectInput, type SessionEvent } from "@qterm/services/sessions";
import { initialConnectionProgress, type ConnectionRouteProgressState } from "./connectionProgress";
import type { WorkspaceRuntimeState } from "./useWorkspaceRuntimeState";
import { connectionIntentAllows, consumeFailureHandler, epochKey, workspaceErrorMessage } from "./workspaceRuntime";

type State = Pick<WorkspaceRuntimeState, "connectionTargetIntents" | "connectionFailureHandlers" | "finishedEpochs" | "nextEpoch" | "isCurrentEpoch">;
interface Runtime {
  sessionId: string | null;
  status: string;
  notice: string;
  connectionProgress: ConnectionRouteProgressState | null;
}
interface Service<R extends Runtime> {
  kind: "files" | "git" | "network";
  update: (blockId: string, update: (runtime: R) => R) => void;
  initial: () => R;
  onEvent: (blockId: string, epoch: number, event: SessionEvent) => void;
  close: (blockId: string) => Promise<void>;
  open: (input: SessionConnectInput, onEvent: (event: SessionEvent) => void) => Promise<string>;
}

/** Files/Git/Network own their event state; this hook owns exclusive connection sequencing. */
export function useRemoteServiceConnection<R extends Runtime>(state: State, service: Service<R>) {
  const { connectionTargetIntents, connectionFailureHandlers, finishedEpochs, nextEpoch, isCurrentEpoch } = state;
  const { kind, update, initial, onEvent, close, open } = service;
  const connect = useCallback(async (blockId: string, profile: ConnectionProfile, auth: SessionAuth, onFailure?: () => void) => {
    if (!connectionIntentAllows(connectionTargetIntents.current, kind, blockId, profile.id)) return;
    await close(blockId);
    if (!connectionIntentAllows(connectionTargetIntents.current, kind, blockId, profile.id)) return;
    const epoch = nextEpoch(blockId);
    const failureKey = `${kind}:${blockId}`;
    update(blockId, () => ({ ...initial(), status: "connecting" }));
    try {
      if (onFailure) connectionFailureHandlers.current.set(failureKey, onFailure);
      update(blockId, () => ({ ...initial(), status: "connecting", connectionProgress: initialConnectionProgress(profile.jumpProfileIds?.length ?? 0) }));
      const sessionId = await open({ profileId: profile.id, auth }, event => onEvent(blockId, epoch, event));
      if (!isCurrentEpoch(blockId, epoch)) await closeSession(sessionId).catch(() => undefined);
      else if (!finishedEpochs.current.has(epochKey(blockId, epoch))) update(blockId, runtime => ({ ...runtime, sessionId }));
    } catch (error) {
      if (isCurrentEpoch(blockId, epoch)) {
        update(blockId, () => ({ ...initial(), status: "failed", notice: workspaceErrorMessage(error) }));
        consumeFailureHandler(connectionFailureHandlers.current, failureKey);
      }
    }
  }, [close, connectionFailureHandlers, connectionTargetIntents, finishedEpochs, initial, isCurrentEpoch, kind, nextEpoch, onEvent, open, update]);

  return { connect };
}
