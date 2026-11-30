import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { FileBrowserPane } from "./FileBrowserPane";
import { commitFileBrowserFontSize } from "./fileBrowserFontSize";
import { listLocalDirectory, readTextFile } from "@qterm/services/files";

vi.mock("@qterm/services/files", () => ({ listLocalDirectory: vi.fn(), readTextFile: vi.fn() }));
vi.mock("./CodeEditor", () => ({ CodeEditor: () => null }));
const runtime = { sessionId: null, kind: "local" as const, status: "connected" as const, hostKeyPrompt: null, notice: "", connectionProgress: null };
afterEach(() => { cleanup(); commitFileBrowserFontSize(undefined); vi.resetAllMocks(); });

it("keeps a virtualized directory anchored through font changes and back navigation", async () => {
  const entries = Array.from({ length: 600 }, (_, i) => ({
    name: `folder-${i}`, path: `/work/folder-${i}`, isDirectory: true, isSymlink: false,
    size: 0, modifiedAt: null, permissionMode: null,
  }));
  vi.mocked(listLocalDirectory)
    .mockResolvedValueOnce({ path: "/work", entries })
    .mockResolvedValueOnce({ path: entries[550].path, entries: [] })
    .mockResolvedValueOnce({ path: "/work", entries: entries.slice(1) });

  render(<FileBrowserPane initialPath="/work" runtime={runtime} onPathChange={vi.fn()}/>);
  const list = await screen.findByRole("list", { name: "文件夹 /work" });
  const viewport = list.closest<HTMLElement>(".file-browser-content")!;
  Object.defineProperty(viewport, "clientHeight", { configurable: true, value: 250 });
  let scrollPosition = 0;
  Object.defineProperty(viewport, "scrollTop", {
    configurable: true,
    get: () => Math.min(scrollPosition, Number.parseFloat(list.style.height) - viewport.clientHeight),
    set: (top: number) => { scrollPosition = top; },
  });
  viewport.scrollTop = 3 + 550.5 * 27;
  fireEvent.scroll(viewport);

  act(() => commitFileBrowserFontSize(20));
  expect(viewport.scrollTop).toBe(3 + 550.5 * 36);
  expect(list.style.height).toBe("21606px");
  expect(list.style.getPropertyValue("--file-row-height")).toBe("36px");
  expect(screen.getAllByRole("listitem").length).toBeLessThan(40);
  act(() => commitFileBrowserFontSize(11));
  expect(viewport.scrollTop).toBe(3 + 550.5 * 27);
  act(() => commitFileBrowserFontSize(20));
  fireEvent.doubleClick(screen.getByRole("listitem", { name: "folder-550" }));
  await screen.findByText("此文件夹为空");

  act(() => commitFileBrowserFontSize(10));
  fireEvent.click(screen.getByRole("button", { name: "返回上级文件夹" }));
  await waitFor(() => expect(viewport.scrollTop).toBe(3 + 549.5 * 27));
  expect(screen.getByRole("listitem", { name: "folder-550" })).toHaveAttribute("aria-posinset", "550");
  expect(listLocalDirectory).toHaveBeenCalledTimes(3);
});

it("restores the visible file when the font changes while reading a preview", async () => {
  const entries = Array.from({ length: 300 }, (_, i) => ({
    name: `file-${i}.txt`, path: `/work/file-${i}.txt`, isDirectory: false, isSymlink: false,
    size: 10, modifiedAt: null, permissionMode: null,
  }));
  vi.mocked(listLocalDirectory).mockResolvedValue({ path: "/work", entries });
  vi.mocked(readTextFile).mockResolvedValue({ content: "hello", revision: "1", modifiedAt: null, size: 5 });
  render(<FileBrowserPane initialPath="/work" runtime={runtime} onPathChange={vi.fn()}/>);
  const list = await screen.findByRole("list", { name: "文件夹 /work" });
  const viewport = list.closest<HTMLElement>(".file-browser-content")!;
  viewport.scrollTop = 3 + 200 * 27;
  fireEvent.scroll(viewport);
  fireEvent.keyDown(screen.getByRole("listitem", { name: "file-200.txt" }), { key: "Enter" });
  const back = await screen.findByRole("button", { name: "返回文件夹" });
  act(() => commitFileBrowserFontSize(20));
  fireEvent.click(back);
  const restored = await screen.findByRole("list", { name: "文件夹 /work" });
  expect(restored.closest<HTMLElement>(".file-browser-content")!.scrollTop).toBe(3 + 200 * 36);
  expect(screen.getByRole("listitem", { name: "file-200.txt" })).toBeInTheDocument();
});
