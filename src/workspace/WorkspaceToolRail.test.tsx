import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createWorkspaceDocument } from "./model";
import { workspaceReducer } from "./reducer";
import { WorkspaceToolRail } from "./WorkspaceToolRail";

const mocks = vi.hoisted(() => ({ dispatch: vi.fn() }));
let document = createWorkspaceDocument();
vi.mock("./WorkspaceProvider", () => ({ useWorkspace: () => ({
  activeWorkspace: document.workspaces[0], runtimes: {}, dispatch: mocks.dispatch, splitTerminalBlock: vi.fn(),
}) }));

beforeEach(() => {
  document = createWorkspaceDocument();
  mocks.dispatch.mockReset();
  mocks.dispatch.mockImplementation(action => { document = workspaceReducer(document, action); });
});
afterEach(cleanup);

it("does not offer an embedded browser", () => {
  render(<WorkspaceToolRail controls={{}} remoteShellIntegrationEnabled={false}/>);
  expect(screen.getByRole("button", { name: "打开终端" })).toBeEnabled();
  expect(screen.queryByRole("button", { name: "浏览器" })).toBeNull();
});
