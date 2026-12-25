import { useCallback } from "react";
import type { ConnectionProfile } from "@qterm/services/profiles";
import { closeSession, connectSession, type SessionAuth, type SessionEvent } from "@qterm/services/sessions";
import { initialConnectionProgress } from "./connectionProgress";
import type { WorkspaceRuntimeState } from "./useWorkspaceRuntimeState";
import { connectionIntentAllows, consumeFailureHandler, defaultRuntime, epochKey, terminalFailureKey, workspaceErrorMessage } from "./workspaceRuntime";

type ConnectionState = Pick<WorkspaceRuntimeState,
  "connectionTargetIntents" | "connectionFailureHandlers" | "finishedEpochs" |
  "nextEpoch" | "isCurrentEpoch" | "updateRuntime" | "terminalSizeReaders" | "pendingInitialDirectories">;
interface TerminalIO {
  closeCurrentSession: (blockId: string) => Promise<void>;
  clearBlockBuffer: (blockId: string, reset?: boolean) => void;
  terminalRestoreDirectory: (blockId: string, profileId: string | null) => string | undefined;
  onSessionEvent: (blockId: string, epoch: number, event: SessionEvent) => void;
  deliverTerminalOutput: (blockId: string, epoch: number, data: Uint8Array, consumed?: () => void) => void;
}

export function useRemoteTerminalConnection(state: ConnectionState, io: TerminalIO) {
  const { connectionTargetIntents, connectionFailureHandlers, finishedEpochs,
    nextEpoch, isCurrentEpoch, updateRuntime, terminalSizeReaders, pendingInitialDirectories } = state;
  const { closeCurrentSession, clearBlockBuffer, terminalRestoreDirectory, onSessionEvent, deliverTerminalOutput } = io;

  const connectBlock = useCallback(async (blockId: string, profile: ConnectionProfile, auth: SessionAuth, onFailure?: () => void) => {
    if (!connectionIntentAllows(connectionTargetIntents.current, "terminal", blockId, profile.id)) return;
    await closeCurrentSession(blockId);
    if (!connectionIntentAllows(connectionTargetIntents.current, "terminal", blockId, profile.id)) return;
    const epoch = nextEpoch(blockId);
    const failureKey = terminalFailureKey(blockId, epoch);
    const key = epochKey(blockId, epoch);
    finishedEpochs.current.delete(key);
    updateRuntime(blockId, () => ({ ...defaultRuntime, kind: "ssh", status: "connecting" }));
    try {
      clearBlockBuffer(blockId, true);
      if (onFailure) connectionFailureHandlers.current.set(failureKey, onFailure);
      const terminalSize = terminalSizeReaders.current.get(blockId)?.() ?? { columns: 80, rows: 24 };
      updateRuntime(blockId, () => ({ ...defaultRuntime, kind: "ssh", status: "connecting", connectionProgress: initialConnectionProgress(profile.jumpProfileIds?.length ?? 0) }));
      const sessionId = await connectSession(
        { profileId: profile.id, auth, terminalSize, initialDirectory: pendingInitialDirectories.current.get(blockId) ?? terminalRestoreDirectory(blockId, profile.id) },
        event => onSessionEvent(blockId, epoch, event),
        (data, consumed) => { if (isCurrentEpoch(blockId, epoch)) deliverTerminalOutput(blockId, epoch, data, consumed); else consumed?.(); },
      );
      if (!isCurrentEpoch(blockId, epoch)) await closeSession(sessionId).catch(() => undefined);
      else if (!finishedEpochs.current.has(key)) updateRuntime(blockId, runtime => ({ ...runtime, sessionId, kind: "ssh" }));
    } catch (error) {
      if (isCurrentEpoch(blockId, epoch)) {
        updateRuntime(blockId, () => ({ ...defaultRuntime, kind: "ssh", status: "failed", notice: workspaceErrorMessage(error) }));
        consumeFailureHandler(connectionFailureHandlers.current, failureKey);
      }
    }
  }, [clearBlockBuffer, closeCurrentSession, connectionFailureHandlers, connectionTargetIntents, deliverTerminalOutput, finishedEpochs, isCurrentEpoch, nextEpoch, onSessionEvent, pendingInitialDirectories, terminalRestoreDirectory, terminalSizeReaders, updateRuntime]);

  return { connectBlock };
}
