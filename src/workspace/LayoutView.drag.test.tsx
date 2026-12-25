import { useReducer } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkspaceCanvas } from "./LayoutView";
import { workspaceReducer } from "./reducer";
import type { WorkspaceDocument } from "./model";

const mocks = vi.hoisted(() => ({ workspace: vi.fn(), mutations: vi.fn() }));
vi.mock("./WorkspaceProvider", () => ({ useWorkspace: mocks.workspace }));
vi.mock("../terminal/TerminalPanel", () => ({ TerminalPanel: () => <div>终端内容</div> }));
const document: WorkspaceDocument = { schemaVersion: 10, activeWorkspaceId: "workspace", recentProfileIds: [], recentGitRepositories: [], workspaces: [{
  id: "workspace", name: "工作区", activeBlockId: "terminal", layout: {
    type: "split", id: "split", direction: "horizontal", ratio: .5,
    first: { type: "terminal", blockId: "terminal", profileId: null, restoreDirectory: null },
    second: { type: "web", blockId: "web", profileId: null },
  },
}] };
function Harness({ visible = true }: { visible?: boolean }) {
  const [state, dispatch] = useReducer(workspaceReducer, document);
  mocks.workspace.mockReturnValue({ document: state, profiles: [], runtimes: {}, networkRuntimes: {},
    dispatch: (action: Parameters<typeof dispatch>[0]) => { mocks.mutations(action); dispatch(action); },
    splitTerminalBlock: vi.fn(), selectBlockTarget: vi.fn(), clearBlockBuffer: vi.fn(), disconnectBlock: vi.fn(), restartLocalBlock: vi.fn(),
    selectNetworkTarget: vi.fn(), disconnectNetworkBlock: vi.fn(),
  });
  return <WorkspaceCanvas workspace={state.workspaces[0]} visible={visible} onRequestClose={vi.fn()} onRequestAuthConnection={vi.fn()}/>;
}
beforeEach(() => {
  mocks.mutations.mockClear();
  class Pointer extends MouseEvent { pointerId: number; constructor(type: string, init: PointerEventInit) { super(type, init); this.pointerId = init.pointerId ?? 1; } }
  vi.stubGlobal("PointerEvent", Pointer);
  Object.defineProperties(HTMLElement.prototype, {
    setPointerCapture: { configurable: true, value: vi.fn() }, hasPointerCapture: { configurable: true, value: () => true }, releasePointerCapture: { configurable: true, value: vi.fn() },
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return this.matches(".workspace-layout-surface") ? new DOMRect(0, 0, 1003, 600) : new DOMRect(0, 0, 100, 30);
  });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });
function begin(view: ReturnType<typeof render>, x = 530, y = 300, source = "terminal") {
  const header = view.container.querySelector<HTMLElement>(`[data-layout-block="${source}"] header`)!;
  fireEvent.pointerDown(header, { button: 0, pointerId: 1, clientX: source === "terminal" ? 100 : 700, clientY: 15 });
  fireEvent.pointerMove(window, { pointerId: 1, clientX: x, clientY: y });
  return header;
}

it.each([["left", 530, 300], ["right", 980, 300], ["top", 750, 30], ["bottom", 750, 570], ["center", 750, 300]] as const)("drops into the retired %s region without mounting a browser", (position, x, y) => {
  const view = render(<Harness/>);
  const page = screen.getByText("旧版网页窗口");
  begin(view, x, y);
  expect(view.container.querySelector('[data-app-overlay="transition"]')).toBeInTheDocument();
  expect(view.container.querySelector(`[data-drop-target="web"] .drop-${position}`)).toBeInTheDocument();
  fireEvent.pointerUp(window, { pointerId: 1, clientX: x, clientY: y });
  expect(mocks.mutations).toHaveBeenCalledWith(expect.objectContaining({ type: "moveBlock", sourceId: "terminal", targetId: "web", position }));
  expect(view.container.querySelector('[data-app-overlay="transition"]')).not.toBeInTheDocument();
  expect(screen.getByText("旧版网页窗口")).toBe(page);
});

it.each(["cancel", "capture", "escape", "blur", "hide", "unmount"])("cancels on %s without committing a split", reason => {
  const view = render(<Harness/>);
  const header = begin(view);
  if (reason === "cancel") fireEvent.pointerCancel(window, { pointerId: 1 });
  if (reason === "capture") fireEvent(header, new PointerEvent("lostpointercapture", { pointerId: 1 }));
  if (reason === "escape") fireEvent.keyDown(window, { key: "Escape" });
  if (reason === "blur") fireEvent.blur(window);
  if (reason === "hide") view.rerender(<Harness visible={false}/>);
  if (reason === "unmount") view.unmount();
  expect(view.container.querySelector('[data-app-overlay="transition"]')).not.toBeInTheDocument();
  fireEvent.pointerUp(window, { pointerId: 1, clientX: 530, clientY: 300 });
  expect(mocks.mutations.mock.calls.some(([action]) => action.type === "moveBlock")).toBe(false);
});

it("uses release coordinates, ignores another pointer and does not drop outside the workspace", () => {
  const view = render(<Harness/>);
  begin(view);
  fireEvent.pointerUp(window, { pointerId: 2, clientX: 530, clientY: 300 });
  expect(view.container.querySelector(".layout-drag-surface")).toBeInTheDocument();
  fireEvent.pointerUp(window, { pointerId: 1, clientX: 1100, clientY: 300 });
  expect(mocks.mutations.mock.calls.some(([action]) => action.type === "moveBlock")).toBe(false);
  expect(view.container.querySelector(".layout-drag-surface")).not.toBeInTheDocument();
});

it("cancels a divider resize without persisting the preview ratio", () => {
  const view = render(<Harness/>);
  const divider = screen.getByRole("separator");
  const host = view.container.querySelector('[data-workspace-block-host="web"]')!;
  const initial = host.getAttribute("style");
  fireEvent.pointerDown(divider, { button: 0, pointerId: 1, clientX: 500, clientY: 300 });
  fireEvent.pointerMove(window, { pointerId: 1, clientX: 700, clientY: 300 });
  expect(host.getAttribute("style")).not.toBe(initial);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(host.getAttribute("style")).toBe(initial);
  expect(mocks.mutations.mock.calls.some(([action]) => action.type === "resizeSplit")).toBe(false);
});
