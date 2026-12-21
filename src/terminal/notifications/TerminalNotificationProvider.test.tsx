import { TerminalProtocolTag as TerminalNotificationTag } from "./TerminalProtocolTag";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TerminalOutputObserver } from "./notificationRuntime";
import { TerminalNotificationProvider, useTerminalNotifications } from "./TerminalNotificationProvider";
import { TerminalNotificationSetting } from "../../components/dialogs/TerminalNotificationSetting";
import { WorkspaceNotificationLabel } from "./WorkspaceNotificationLabel";
import { createTerminalNode } from "../../workspace/model";
import { DesktopEnvironments, serverKey } from "../../remoteRuntime/desktop/environments";
const mocks = vi.hoisted(() => ({ getBody: vi.fn(), updateBody: vi.fn(), get: vi.fn(), update: vi.fn(), send: vi.fn(), observer: null as TerminalOutputObserver | null, epoch: 1, native: false, isFocused: vi.fn(async () => true), nativeFocus: null as ((event: { payload: boolean }) => void) | null }));
const member = vi.hoisted(() => ({ port: undefined as { foreground(): boolean; entry: { name: string } } | undefined }));
vi.mock("../../remoteRuntime/desktop/frame", () => ({ get framePort() { return member.port; } }));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => mocks.native }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ isFocused: mocks.isFocused, onFocusChanged: async (callback: (event: { payload: boolean }) => void) => { mocks.nativeFocus = callback; return () => { mocks.nativeFocus = null; }; } }) }));
vi.mock("../../lib/tauri/notifications", () => ({ getNotificationBodySettings: mocks.getBody, updateNotificationBodySettings: mocks.updateBody, getNotificationSettings: mocks.get, updateNotificationSettings: mocks.update, sendTerminalNotification: mocks.send }));
const source = { id: "w", name: "工作区", activeBlockId: "a", layout: createTerminalNode(null, "a") };
const workspace = { document: { activeWorkspaceId: "other", workspaces: [source] }, runtimes: {}, getTerminalEpoch: () => mocks.epoch, registerTerminalOutputObserver: (observer: TerminalOutputObserver) => { mocks.observer = observer; return () => { mocks.observer = null; }; } };
vi.mock("../../workspace/WorkspaceProvider", () => ({ useWorkspace: () => workspace }));
function NoticeProbe() { const { notice, dismissNotice } = useTerminalNotifications(); return notice ? <output onClick={() => dismissNotice(notice.revision)}>{notice.workspaceId}:{notice.count}</output> : null; }
function Harness({ sourceHidden = false, split = false }: { sourceHidden?: boolean; split?: boolean }) {
  return <TerminalNotificationProvider>
    <TerminalNotificationSetting/><NoticeProbe/>
    <section className="workspace-stage">
      <div className="workspace-stage-content">
        <div className="workspace-canvas-stage" aria-hidden={sourceHidden}>
          <section data-layout-block="a" tabIndex={0}>
            <textarea aria-label="终端输入"/><TerminalNotificationTag blockId="a" connected/>
          </section>
          {split && <section data-layout-block="b"><textarea aria-label="分屏输入"/></section>}
        </div>
      </div>
    </section>
  </TerminalNotificationProvider>;
}
function BackgroundMember() { return <section className="remote-workbench-frame workspace-stage-content" hidden inert/>; }
const feed = (value: string, epoch = 1) => act(() => mocks.observer?.("a", epoch, new TextEncoder().encode(value)));
beforeEach(() => {
  vi.clearAllMocks();
  workspace.document.activeWorkspaceId = "other";
  mocks.native = false;
  mocks.isFocused.mockResolvedValue(true);
  mocks.epoch = 1;
  mocks.get.mockResolvedValue(false);
  mocks.getBody.mockResolvedValue(false);
  mocks.updateBody.mockResolvedValue(undefined);
  mocks.update.mockResolvedValue(undefined);
  mocks.send.mockResolvedValue(undefined);
  vi.spyOn(document, "hasFocus").mockReturnValue(false);
});
afterEach(() => { cleanup(); member.port = undefined; document.documentElement.removeAttribute("data-remote-foreground"); vi.unstubAllGlobals(); vi.restoreAllMocks(); });
describe("experimental terminal notification controls", () => {
  it("respects saved off, saves enabling, shows unread then clears immediately after disabling", async () => {
    render(<Harness/>);
    const toggle = screen.getByRole("switch", { name: "终端通知" });
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).not.toBeChecked(); expect(screen.getByText("实验功能")).toBeInTheDocument();
    feed("\x07"); expect(mocks.send).not.toHaveBeenCalled();
    fireEvent.click(toggle);
    await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    expect(mocks.update).toHaveBeenCalledWith(true);
    feed("\x1b]9;done\x07");
    expect(screen.getByRole("button", { name: "终端有未读通知，点击查看" })).toBeInTheDocument();
    expect(mocks.send).toHaveBeenCalledTimes(1);
    fireEvent.click(toggle);
    await waitFor(() => expect(screen.getByRole("button", { name: "终端协议支持" })).toHaveAttribute("data-state", "ready"));
    feed("\x07"); expect(mocks.send).toHaveBeenCalledTimes(1);
  });
  it("keeps OSC 9 text alerts while ignoring title and progress reports", async () => {
    mocks.get.mockResolvedValue(true);
    mocks.getBody.mockResolvedValue(true);
    render(<Harness/>);
    await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    feed("\x1b]0;Title\x07\x1b]2;Other\x07\x1b]9;4;1;50\x07");
    expect(mocks.send).not.toHaveBeenCalled();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
    feed("\x1b]9;任务完成\x1b\\");
    await waitFor(() => expect(mocks.send).toHaveBeenCalledWith("本地终端 · 工作区", "任务完成"));
    expect(screen.getByRole("button", { name: "终端有未读通知，点击查看" })).toBeInTheDocument();
  });
  it("preserves the switch after a failed save and fails closed after a failed read", async () => {
    mocks.get.mockRejectedValue({ message: "读取失败" });
    render(<Harness/>); await screen.findByText("读取失败");
    mocks.update.mockRejectedValue({ message: "保存失败" });
    fireEvent.click(screen.getByRole("switch", { name: "终端通知" })); await screen.findByText("保存失败");
    expect(screen.getByRole("switch", { name: "终端通知" })).not.toBeChecked();
    feed("\x07"); expect(mocks.send).not.toHaveBeenCalled();
  });
  it("ignores old epochs, suppresses focused alerts and keeps unread on native failure", async () => {
    mocks.get.mockResolvedValue(true); mocks.send.mockRejectedValue(new Error("native unavailable"));
    render(<Harness/>); await screen.findByRole("button");
    feed("\x07", 0); expect(mocks.send).not.toHaveBeenCalled();
    vi.mocked(document.hasFocus).mockReturnValue(true);
    act(() => screen.getByRole("button").parentElement!.focus());
    feed("\x07"); expect(screen.getByRole("button")).toHaveAttribute("data-state", "ready");
    vi.mocked(document.hasFocus).mockReturnValue(false);
    feed("\x07"); await waitFor(() => expect(mocks.send).toHaveBeenCalledOnce());
    expect(screen.getByRole("button")).toHaveAttribute("aria-label", "终端有未读通知，点击查看");
    expect(await screen.findByRole("alert")).toHaveTextContent("native unavailable");
    vi.mocked(document.hasFocus).mockReturnValue(true);
    fireEvent(window, new Event("focus"));
    expect(screen.getByRole("button")).toHaveAttribute("data-state", "ready");
  });
  it("clears the first Windows notification when WebView2 has focus but the shell reports false at startup", async () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("Win32");
    mocks.native = true;
    mocks.isFocused.mockResolvedValue(false);
    mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    const view = render(<Harness sourceHidden/>);
    const tag = await screen.findByRole("button", { name: "终端通知已启用（实验功能）", hidden: true });
    feed("\x1b]9;done\x07");
    expect(tag).toHaveAttribute("aria-label", "终端有未读通知，点击查看");
    workspace.document.activeWorkspaceId = "w";
    view.rerender(<Harness/>);
    act(() => screen.getByRole("textbox").focus());
    expect(tag).toHaveAccessibleName("终端通知已启用（实验功能）");
    feed("\x07");
    expect(tag).toHaveAccessibleName("终端通知已启用（实验功能）");
    expect(mocks.send).not.toHaveBeenCalled();
  });

  it("uses native window blur even when the WebView still reports focus", async () => {
    mocks.native = true; mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    workspace.document.activeWorkspaceId = "w";
    render(<><Harness/><BackgroundMember/></>); await screen.findByRole("button");
    act(() => { screen.getByRole("textbox").focus(); mocks.nativeFocus?.({ payload: false }); });
    feed("\x07");
    await waitFor(() => expect(mocks.send).toHaveBeenCalledOnce());
    fireEvent(window, new Event("focus"));
    expect(screen.getByRole("button")).toHaveAttribute("aria-label", "终端有未读通知，点击查看");
    act(() => mocks.nativeFocus?.({ payload: true }));
    expect(screen.getByRole("button")).toHaveAccessibleName("终端通知已启用（实验功能）");
  });

  it("keeps the focused terminal read alongside a hidden runtime, and clears unread when returning from a sibling", async () => {
    mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    workspace.document.activeWorkspaceId = "w";
    render(<><Harness split/><BackgroundMember/></>);
    const tag = await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    const input = screen.getByRole("textbox", { name: "终端输入" });
    act(() => input.focus());
    feed("\x1b]777;notify;Codex;已完成\x07");
    expect(tag).toHaveAccessibleName("终端通知已启用（实验功能）");
    act(() => screen.getByRole("textbox", { name: "分屏输入" }).focus());
    feed("\x1b]9;任务完成\x07");
    expect(tag).toHaveAccessibleName("终端有未读通知，点击查看");
    act(() => input.focus());
    expect(tag).toHaveAccessibleName("终端通知已启用（实验功能）");
    expect(mocks.send).not.toHaveBeenCalled();
  });

  it("routes a notification when an inactive workspace still holds DOM focus", async () => {
    mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    workspace.document.activeWorkspaceId = "w";
    const view = render(<Harness/>);
    await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    const input = screen.getByRole("textbox");
    act(() => input.focus());
    workspace.document.activeWorkspaceId = "other";
    view.rerender(<Harness sourceHidden/>);
    expect(document.activeElement).toBe(input);
    feed("\x1b]9;Done\x07");
    expect(screen.getByText("w:1")).toBeInTheDocument();
    expect(mocks.send).not.toHaveBeenCalled();
  });

  it("clears repeated notifications when the workspace reveals an already focused terminal", async () => {
    mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
    const tree = (id: string) => {
      workspace.document = { ...workspace.document, activeWorkspaceId: id };
      return <TerminalNotificationProvider>
        <WorkspaceNotificationLabel workspace={source}/>
        <section aria-hidden={id !== "w"} data-layout-block="a">
          <textarea/><TerminalNotificationTag blockId="a" connected/>
        </section>
      </TerminalNotificationProvider>;
    };
    const view = render(tree("w"));
    await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    const label = screen.getByText("工作区").parentElement!;
    const input = screen.getByRole("textbox");
    const focus = vi.fn();
    input.addEventListener("focusin", focus);
    act(() => input.focus());
    for (const message of ["\x1b]9;done\x07", "\x1b]777;notify;Build;done\x07"]) {
      view.rerender(tree("other"));
      feed(message);
      expect(label).toHaveAttribute("data-unread", "true");
      view.rerender(tree("w"));
      expect(input).toHaveFocus();
      expect(label).not.toHaveAttribute("data-unread");
      view.rerender(tree("other"));
      expect(label).not.toHaveAttribute("data-unread");
    }
    expect(focus).toHaveBeenCalledOnce();
  });

  it("rechecks the retained terminal when its server returns to the foreground", async () => {
    mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    const host = new DesktopEnvironments({ connect: async url => url, disconnect: async () => {} });
    await host.connect({ id: "build", name: "远程", endpoint: "https://build.test" });
    const key = serverKey("build");
    member.port = host.frame(host.find(key)!, vi.fn());
    workspace.document.activeWorkspaceId = "w";
    render(<Harness/>);
    const tag = await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    act(() => screen.getByRole("textbox").focus());
    act(() => host.focus("local"));
    feed("\x07");
    expect(tag).toHaveAccessibleName("终端有未读通知，点击查看");
    act(() => host.focus(key));
    expect(tag).toHaveAccessibleName("终端通知已启用（实验功能）");
  });

  it("preserves local unread without showing a local bubble while another runtime owns the foreground", async () => {
    mocks.native = true; mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    document.documentElement.setAttribute("data-remote-foreground", "");
    render(<Harness/>);
    const tag = await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    feed("\x1b]9;Done\x07");
    expect(tag).toHaveAccessibleName("终端有未读通知，点击查看");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    act(() => { screen.getByRole("textbox").focus(); mocks.nativeFocus?.({ payload: true }); });
    expect(tag).toHaveAccessibleName("终端有未读通知，点击查看");
    expect(mocks.send).not.toHaveBeenCalled();
  });

  it("keeps a background server unread while the desktop has focus, then acknowledges its focused input", async () => {
    mocks.get.mockResolvedValue(true);
    const foreground = vi.fn(() => false);
    member.port = { foreground, entry: { name: "远程" } };
    const hostDocument = document.implementation.createHTMLDocument();
    vi.spyOn(hostDocument, "hasFocus").mockReturnValue(true);
    vi.stubGlobal("parent", { document: hostDocument });
    render(<Harness/>);
    const tag = await screen.findByRole("button", { name: "终端通知已启用（实验功能）" });
    feed("\x1b]9;服务任务完成\x07");
    expect(tag).toHaveAccessibleName("终端有未读通知，点击查看");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(mocks.send).not.toHaveBeenCalled();

    foreground.mockReturnValue(true);
    workspace.document.activeWorkspaceId = "w";
    vi.mocked(document.hasFocus).mockReturnValue(true);
    act(() => screen.getByRole("textbox").focus());
    expect(tag).toHaveAccessibleName("终端通知已启用（实验功能）");
  });

  it("respects saved body opt-out and includes OSC content after enabling", async () => {
    mocks.get.mockResolvedValue(true);
    render(<Harness/>); await screen.findByRole("button");
    expect(screen.getByRole("switch", { name: "显示通知正文" })).not.toBeChecked();
    feed("\x1b]777;notify;Codex;完成了检查\x07");
    expect(mocks.send).toHaveBeenLastCalledWith("本地终端 · 工作区", "");
    fireEvent.click(screen.getByRole("switch", { name: "显示通知正文" }));
    await waitFor(() => expect(mocks.updateBody).toHaveBeenCalledWith(true));
    // Reset limiter by toggling the master switch without changing the body preference.
    fireEvent.click(screen.getByRole("switch", { name: "终端通知" }));
    await waitFor(() => expect(screen.getByRole("switch", { name: "终端通知" })).not.toBeChecked());
    fireEvent.click(screen.getByRole("switch", { name: "终端通知" }));
    await screen.findByRole("button");
    feed("\x1b]777;notify;Codex;完成了检查\x07");
    expect(mocks.send).toHaveBeenLastCalledWith("本地终端 · 工作区", "Codex：完成了检查");
  });

  it("routes foreground cross-workspace events to a merged bubble without OS alerts or implicit read", async () => {
    mocks.get.mockResolvedValue(true);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    const view = render(<><Harness/><BackgroundMember/></>); await screen.findByRole("button");
    feed("Downloading release package...\r\x1b[32m25%\x1b[0m\x1b]9;4;1;25\x07");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.getByRole("button")).toHaveAccessibleName("终端通知已启用（实验功能）");
    feed("\x1b]777;notify;Codex;已完成\x07"); feed("\x07");
    expect(screen.getByText("w:2")).toBeInTheDocument();
    expect(mocks.send).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("w:2"));
    expect(screen.queryByText("w:2")).not.toBeInTheDocument();
    expect(screen.getByRole("button")).toHaveAttribute("aria-label", "终端有未读通知，点击查看");
    workspace.document.activeWorkspaceId = "w";
    feed("\x07");
    expect(screen.queryByText("w:1")).not.toBeInTheDocument();
    workspace.document.activeWorkspaceId = "other";
    feed("\x07");
    expect(screen.getByText("w:1")).toBeInTheDocument();
    fireEvent(window, new Event("blur"));
    expect(screen.queryByText("w:1")).not.toBeInTheDocument();
    view.unmount();
  });

});
