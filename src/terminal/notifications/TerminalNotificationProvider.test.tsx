import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { updateNotificationSettings } from "@qterm/services/notifications";
import { createTerminalNode } from "../../workspace/model";
import { TerminalNotificationProvider, useTerminalNotifications } from "./TerminalNotificationProvider";
import type { TerminalOutputObserver } from "./notificationRuntime";

let observer: TerminalOutputObserver | undefined;
const source = { id: "w", name: "工作区", activeBlockId: "a", layout: createTerminalNode(null, "a") };
const workspace = {
  document: { activeWorkspaceId: "other", workspaces: [source] },
  runtimes: {},
  getTerminalEpoch: () => 1,
  registerTerminalOutputObserver: (callback: TerminalOutputObserver) => {
    observer = callback;
    return () => { observer = undefined; };
  },
};
vi.mock("../../workspace/WorkspaceProvider", () => ({ useWorkspace: () => workspace }));

function Probe() {
  const { notice, ready, enabled, unread } = useTerminalNotifications();
  return <section data-layout-block="a">
    <textarea aria-label="终端输入"/>
    {ready && <output>{enabled ? "已启用" : "未启用"}</output>}
    {unread("a") && <span>未读</span>}
    {notice && <span>{notice.workspaceId}:{notice.count}</span>}
  </section>;
}

async function mount(enabled = true) {
  await updateNotificationSettings(enabled);
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  const view = render(<TerminalNotificationProvider><Probe/></TerminalNotificationProvider>);
  await waitFor(() => expect(screen.getByText(enabled ? "已启用" : "未启用")).toBeInTheDocument());
  return view;
}

const feed = (message: string, epoch = 1) => act(() => observer?.("a", epoch, new TextEncoder().encode(message)));

afterEach(async () => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  await updateNotificationSettings(false);
});

it("ignores output by default and releases the observer on unmount", async () => {
  const view = await mount(false);
  feed("\x07");
  expect(screen.queryByText("未读")).toBeNull();
  view.unmount();
  expect(observer).toBeUndefined();
});

it("merges foreground notices, dismisses them on blur and acknowledges on focus", async () => {
  await mount();
  feed("\x1b]9;4;1;25\x07");
  feed("\x07", 0);
  expect(screen.queryByText("未读")).toBeNull();
  feed("\x1b]777;notify;任务;已完成\x07");
  feed("\x07");
  expect(screen.getByText("w:2")).toBeInTheDocument();
  fireEvent(window, new Event("blur"));
  expect(screen.queryByText("w:2")).toBeNull();
  expect(screen.getByText("未读")).toBeInTheDocument();
  act(() => screen.getByRole("textbox").focus());
  feed("\x07");
  expect(screen.queryByText("未读")).toBeNull();
});

it("keeps background alerts in the page without requesting system permissions", async () => {
  const notification = Object.assign(vi.fn(), { requestPermission: vi.fn() });
  vi.stubGlobal("Notification", notification);
  await mount();
  vi.mocked(document.hasFocus).mockReturnValue(false);
  feed("\x1b]9;done\x07");
  expect(screen.getByText("未读")).toBeInTheDocument();
  expect(screen.queryByText("w:1")).toBeNull();
  expect(notification.requestPermission).not.toHaveBeenCalled();
  expect(notification).not.toHaveBeenCalled();
});
