import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MemberTabs } from "./MemberTabs";

const state = vi.hoisted(() => {
  const source = { id: "source", name: "通知", activeBlockId: "terminal-source", layout: { type: "terminal", blockId: "terminal-source", profileId: null } };
  const other = { id: "other", name: "其他", activeBlockId: "terminal-other", layout: { type: "terminal", blockId: "terminal-other", profileId: null } };
  const workspace = {
    document: { activeWorkspaceId: other.id, workspaces: [other, source] },
    hydrated: true,
    dispatch: vi.fn((action: { type: string; workspaceId?: string }) => {
      if (action.type === "selectWorkspace" && action.workspaceId) workspace.document.activeWorkspaceId = action.workspaceId;
    }),
  };
  return {
    frame: { publish: vi.fn() },
    workspace,
    batch: { countSessions: vi.fn(() => 0), prepareClose: vi.fn(async () => vi.fn()) },
    notifications: { unread: vi.fn((blockId: string) => blockId === "terminal-source"), acknowledge: vi.fn() },
    focusWorkspaceBlock: vi.fn(() => true),
    commands: undefined as { select(id: string): void } | undefined,
  };
});

vi.mock("./frame", () => ({ get framePort() { return state.frame; } }));
vi.mock("../../workspace/WorkspaceProvider", () => ({ useWorkspace: () => state.workspace }));
vi.mock("../../workspace/useWorkspaceBatchActions", () => ({ useWorkspaceBatchActions: () => state.batch }));
vi.mock("../../terminal/notifications/TerminalNotificationProvider", () => ({ useTerminalNotifications: () => state.notifications }));
vi.mock("../../workspace/workspaceFocus", () => ({ focusWorkspaceBlock: state.focusWorkspaceBlock }));

const props = { disabled: false, requestClose: vi.fn(), onReorderSelection: vi.fn() };

beforeEach(() => {
  vi.clearAllMocks();
  state.focusWorkspaceBlock.mockReturnValue(true);
  state.workspace.document.activeWorkspaceId = "other";
  state.frame.publish.mockImplementation((_tabs: unknown, commands: { select(id: string): void }) => {
    state.commands = commands;
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it("acknowledges a remote notification after selecting and actually focusing its workspace block", () => {
  render(<MemberTabs {...props}/>);

  expect(state.frame.publish.mock.calls[0]?.[0].items).toEqual([
    { id: "other", name: "其他", unread: false },
    { id: "source", name: "通知", unread: true },
  ]);
  act(() => state.commands?.select("source"));

  expect(state.focusWorkspaceBlock).toHaveBeenCalledWith("terminal-source");
  expect(state.notifications.acknowledge).toHaveBeenCalledWith("terminal-source");
});

it("keeps a remote notification unread when the workspace focus request fails", () => {
  vi.stubGlobal("requestAnimationFrame", vi.fn());
  state.focusWorkspaceBlock.mockReturnValue(false);
  render(<MemberTabs {...props}/>);

  act(() => state.commands?.select("source"));

  expect(state.focusWorkspaceBlock).toHaveBeenCalledWith("terminal-source");
  expect(state.notifications.acknowledge).not.toHaveBeenCalled();
});

it("acknowledges synchronously when the hidden remote iframe receives a host selection", () => {
  vi.stubGlobal("requestAnimationFrame", vi.fn());
  render(<MemberTabs {...props}/>);

  act(() => state.commands?.select("source"));

  expect(state.notifications.acknowledge).toHaveBeenCalledWith("terminal-source");
  expect(globalThis.requestAnimationFrame).not.toHaveBeenCalled();
});

it("retries after the selected remote workspace mounts its terminal controller", () => {
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { callback(0); return 1; });
  state.focusWorkspaceBlock.mockReturnValueOnce(false).mockReturnValue(true);
  render(<MemberTabs {...props}/>);

  act(() => state.commands?.select("source"));

  expect(state.focusWorkspaceBlock).toHaveBeenCalledTimes(2);
  expect(state.notifications.acknowledge).toHaveBeenCalledWith("terminal-source");
});
