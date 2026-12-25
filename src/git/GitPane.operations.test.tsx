import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { GitSnapshot } from "@qterm/services/git";
import { api, deferred, setupGitPaneTests, snapshot } from "./GitPane.testHarness";
import { GitPane } from "./GitPane";

setupGitPaneTests();

describe("GitPane merge, operations, and remote routing", () => {
  it("stages the exact unstaged multi-selection from its context menu", async () => {
    const changes = [
      { path: "src/first.ts", originalPath: null, status: "M", staged: false, conflict: false },
      { path: "src/middle.ts", originalPath: null, status: "U", staged: false, conflict: false },
      { path: "src/last.ts", originalPath: null, status: "D", staged: false, conflict: false },
    ] satisfies GitSnapshot["changes"];
    api.snapshot.mockResolvedValueOnce({ ...snapshot, changes });
    render(<GitPane blockId="git-stage-selection" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");

    const first = screen.getByRole("button", { name: "预览工作区更改 src/first.ts" });
    const last = screen.getByRole("button", { name: "预览工作区更改 src/last.ts" });
    fireEvent.click(first);
    fireEvent.click(last, { ctrlKey: true });
    fireEvent.contextMenu(first, { clientX: 40, clientY: 60 });
    const menu = screen.getByRole("menu", { name: "Git 更改操作" });
    expect(within(menu).getByRole("menuitem", { name: "将 2 个文件添加到暂存区" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "抛弃 2 个文件的更改" })).toBeInTheDocument();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "将 2 个文件添加到暂存区" }));

    await waitFor(() => expect(api.stage).toHaveBeenCalledWith("D:/work/project", ["src/first.ts", "src/last.ts"]));
    expect(api.stage).toHaveBeenCalledTimes(1);
    expect(api.discard).not.toHaveBeenCalled();
  });

  it("multi-selects staged changes and unstages the exact context-menu selection", async () => {
    const changes = [
      { path: "src/a.ts", originalPath: null, status: "M", staged: true, conflict: false },
      { path: "src/b.ts", originalPath: null, status: "A", staged: true, conflict: false },
      { path: "src/c.ts", originalPath: null, status: "D", staged: true, conflict: false },
    ] satisfies GitSnapshot["changes"];
    api.snapshot.mockResolvedValueOnce({ ...snapshot, changes });
    render(<GitPane blockId="git-unstage-selection" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");

    const first = screen.getByRole("button", { name: "预览已暂存更改 src/a.ts" });
    const middle = screen.getByRole("button", { name: "预览已暂存更改 src/b.ts" });
    const last = screen.getByRole("button", { name: "预览已暂存更改 src/c.ts" });
    fireEvent.contextMenu(middle, { clientX: 30, clientY: 40 });
    expect(middle).toHaveAttribute("aria-pressed", "true");
    expect(first).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByRole("menuitem", { name: "取消暂存" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });

    fireEvent.click(first);
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.click(last, { shiftKey: true });
    expect(first).toHaveAttribute("aria-pressed", "true");
    expect(middle).toHaveAttribute("aria-pressed", "true");
    expect(last).toHaveAttribute("aria-pressed", "true");
    fireEvent.keyDown(last, { key: "F10", shiftKey: true });
    fireEvent.click(screen.getByRole("menuitem", { name: "取消暂存 3 个文件" }));

    await waitFor(() => expect(api.unstage).toHaveBeenCalledWith("D:/work/project", ["src/a.ts", "src/b.ts", "src/c.ts"]));
    expect(api.unstage).toHaveBeenCalledTimes(1);
  });

  it("selects multiple unstaged files and confirms one exact discard batch", async () => {
    const changes = [
      { path: "src/first.ts", originalPath: null, status: "M", staged: false, conflict: false },
      { path: "src/untracked.ts", originalPath: null, status: "U", staged: false, conflict: false },
      { path: "src/last.ts", originalPath: null, status: "D", staged: false, conflict: false },
    ] satisfies GitSnapshot["changes"];
    const dirty = { ...snapshot, changes } satisfies GitSnapshot;
    const clean = { ...dirty, changes: [] } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(dirty);
    api.discard.mockResolvedValueOnce(clean);
    render(<GitPane blockId="git-discard" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");

    const first = screen.getByRole("button", { name: "预览工作区更改 src/first.ts" });
    const untracked = screen.getByRole("button", { name: "预览工作区更改 src/untracked.ts" });
    const last = screen.getByRole("button", { name: "预览工作区更改 src/last.ts" });
    fireEvent.click(first);
    expect(screen.getByRole("status")).toHaveTextContent("再次点击打开预览");
    expect(api.changeDiff).not.toHaveBeenCalled();
    fireEvent.click(last, { ctrlKey: true });
    expect(screen.queryByText("已选择，再次点击打开预览")).not.toBeInTheDocument();
    expect(api.changeDiff).not.toHaveBeenCalled();
    expect(first).toHaveAttribute("aria-pressed", "true");
    expect(last).toHaveAttribute("aria-pressed", "true");
    expect(untracked).toHaveAttribute("aria-pressed", "false");

    fireEvent.contextMenu(first, { clientX: 40, clientY: 60 });
    const menu = screen.getByRole("menu", { name: "Git 更改操作" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: "抛弃 2 个文件的更改" }));
    const confirmation = screen.getByRole("dialog", { name: "抛弃 2 个文件的更改？" });
    expect(confirmation).toHaveTextContent("2 个已跟踪文件");
    expect(confirmation).toHaveTextContent("已暂存的更改和现有提交不会受到影响");
    expect(confirmation).toHaveTextContent("src/first.ts");
    expect(confirmation).toHaveTextContent("src/last.ts");
    expect(api.discard).not.toHaveBeenCalled();
    fireEvent.click(within(confirmation).getByRole("button", { name: "确认抛弃 2 个更改" }));
    await waitFor(() => expect(api.discard).toHaveBeenCalledWith("D:/work/project", ["src/first.ts", "src/last.ts"]));
    expect(screen.queryByRole("dialog", { name: "抛弃 2 个文件的更改？" })).not.toBeInTheDocument();
  });

  it("uses range selection, keyboard context menu, and explains untracked deletion before discard", async () => {
    const changes = [
      { path: "a.ts", originalPath: null, status: "M", staged: false, conflict: false },
      { path: "b.ts", originalPath: null, status: "U", staged: false, conflict: false },
      { path: "c.ts", originalPath: null, status: "D", staged: false, conflict: false },
    ] satisfies GitSnapshot["changes"];
    api.snapshot.mockResolvedValueOnce({ ...snapshot, changes });
    render(<GitPane blockId="git-range" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    const first = screen.getByRole("button", { name: "预览工作区更改 a.ts" });
    const last = screen.getByRole("button", { name: "预览工作区更改 c.ts" });
    fireEvent.click(first);
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.click(last, { shiftKey: true });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByRole("button", { name: "预览工作区更改 b.ts" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.keyDown(last, { key: "F10", shiftKey: true });
    fireEvent.click(screen.getByRole("menuitem", { name: "抛弃 3 个文件的更改" }));
    const confirmation = screen.getByRole("dialog", { name: "抛弃 3 个文件的更改？" });
    expect(confirmation).toHaveTextContent("2 个已跟踪文件");
    expect(confirmation).toHaveTextContent("永久删除 1 个未跟踪文件");
    fireEvent.click(within(confirmation).getByRole("button", { name: "取消" }));
    expect(api.discard).not.toHaveBeenCalled();
    await waitFor(() => expect(last).toHaveFocus());
  });

  it("refreshes the snapshot and closes stale confirmation after discard failure", async () => {
    const dirty = { ...snapshot, changes: [{ path: "changed.ts", originalPath: null, status: "M", staged: false, conflict: false }] } satisfies GitSnapshot;
    const recovered = { ...dirty, changes: [] } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(dirty).mockResolvedValueOnce(recovered);
    api.discard.mockRejectedValueOnce({ code: "gitCommandFailed", message: "只完成了部分操作，请检查最新状态" });
    render(<GitPane blockId="git-discard-failure" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.contextMenu(screen.getByRole("button", { name: "预览工作区更改 changed.ts" }), { clientX: 30, clientY: 40 });
    fireEvent.click(screen.getByRole("menuitem", { name: "抛弃更改" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "抛弃 1 个文件的更改？" })).getByRole("button", { name: "确认抛弃 1 个更改" }));
    await waitFor(() => expect(api.snapshot).toHaveBeenCalledTimes(2));
    expect(screen.queryByRole("dialog", { name: "抛弃 1 个文件的更改？" })).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("只完成了部分操作，请检查最新状态");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByText("工作区干净")).toBeInTheDocument();
  });

  it("opens staged and worktree previews without stealing the stage actions", async () => {
    render(<GitPane blockId="git-preview" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");

    const staged = screen.getByRole("button", { name: "预览已暂存更改 src/staged.ts" });
    fireEvent.click(staged);
    expect(staged).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("status")).toHaveTextContent("已选择，再次点击打开预览");
    expect(api.changeDiff).not.toHaveBeenCalled();
    fireEvent.click(staged);
    await screen.findByRole("dialog", { name: "预览 Git 更改" });
    await waitFor(() => expect(api.changeDiff).toHaveBeenCalledWith("D:/work/project", "src/staged.ts", true));
    fireEvent.click(screen.getByRole("button", { name: "关闭" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "预览 Git 更改" })).not.toBeInTheDocument());

    const worktree = screen.getByRole("button", { name: "预览工作区更改 src/new.ts" });
    fireEvent.click(worktree);
    expect(worktree).toHaveAttribute("aria-pressed", "true");
    expect(api.changeDiff).toHaveBeenCalledTimes(1);
    fireEvent.click(worktree);
    await waitFor(() => expect(api.changeDiff).toHaveBeenCalledWith("D:/work/project", "src/new.ts", false));
    fireEvent.click(screen.getByRole("button", { name: "关闭" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "预览 Git 更改" })).not.toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: "暂存 src/new.ts" }));
    await waitFor(() => expect(api.stage).toHaveBeenCalledWith("D:/work/project", ["src/new.ts"]));
    expect(api.changeDiff).toHaveBeenCalledTimes(2);
  });

  it("confirms merge direction for local or remote refs and records conflicts as attention", async () => {
    const cleanSnapshot = {
      ...snapshot,
      changes: [],
      branches: [
        ...snapshot.branches,
        { refName: "refs/heads/feature/local", name: "feature/local", kind: "local", oid: "111111111111", current: false, upstream: null, upstreamRef: null },
        { refName: "refs/remotes/origin/release", name: "origin/release", kind: "remote", oid: "222222222222", current: false, upstream: null, upstreamRef: null },
      ],
    } satisfies GitSnapshot;
    const conflicted = {
      ...cleanSnapshot,
      mergeInProgress: true,
      changes: [{ path: "src/conflict.ts", originalPath: null, status: "!", staged: false, conflict: true, conflictKind: "bothModified" }],
    } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(cleanSnapshot);
    api.mergeBranch.mockResolvedValueOnce(conflicted);
    render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");

    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "合并分支…" }));
    const dialog = screen.getByRole("dialog", { name: "合并分支" });
    const sourceGroup = within(dialog).getByRole("group", { name: "源分支" });
    const targetGroup = within(dialog).getByRole("group", { name: "目标分支" });
    expect(sourceGroup).toBeInTheDocument();
    expect(targetGroup).toHaveTextContent("当前main");
    expect(sourceGroup.querySelector(".git-merge-node-title")).toHaveTextContent("源分支");
    expect(targetGroup.querySelector(".git-merge-node-title")).toHaveTextContent("目标分支");
    const source = within(sourceGroup).getByRole("combobox", { name: "源分支" });
    expect(within(targetGroup).queryByRole("combobox")).not.toBeInTheDocument();
    expect(within(targetGroup).getByLabelText("目标分支 main")).toHaveTextContent("main");
    expect(within(source).queryByRole("option", { name: /main/ })).not.toBeInTheDocument();
    fireEvent.change(source, { target: { value: "refs/remotes/origin/release" } });
    expect(sourceGroup).toHaveTextContent("远程");
    expect(within(dialog).getByLabelText("origin/release → main")).toBeInTheDocument();
    expect(within(dialog).getByText("使用 Git 默认策略合并；不会自动 Fetch 或 Stash。")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "取消合并" })).toBeInTheDocument();
    const requestMerge = within(dialog).getByRole("button", { name: "合并到 main" });
    requestMerge.focus();
    fireEvent.click(requestMerge);
    let confirmation = screen.getByRole("dialog", { name: "确认合并分支？" });
    expect(confirmation.closest(".dialog-scrim")).toHaveClass("git-merge-confirmation-scrim");
    expect(dialog).toHaveAttribute("inert");
    expect(dialog).toHaveAttribute("aria-hidden", "true");
    expect(confirmation).toHaveTextContent("origin/release → main");
    expect(within(confirmation).getByRole("button", { name: "返回" })).toHaveFocus();
    expect(api.mergeBranch).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "确认合并分支？" })).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "合并分支" })).not.toHaveAttribute("inert");
    expect(requestMerge).toHaveFocus();

    fireEvent.click(requestMerge);
    confirmation = screen.getByRole("dialog", { name: "确认合并分支？" });
    fireEvent.click(within(confirmation).getByRole("button", { name: "确认合并" }));
    await waitFor(() => expect(api.mergeBranch).toHaveBeenCalledWith("D:/work/project", "refs/remotes/origin/release"));

    expect(await screen.findByText("合并未完成")).toBeInTheDocument();
    expect(screen.getByText("1 个冲突等待解决")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "继续合并" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    expect(screen.getByRole("menuitem", { name: "拉取" })).toBeDisabled();
    fireEvent.click(screen.getByRole("menuitem", { name: "操作记录" }));
    expect(within(screen.getByRole("dialog", { name: "Git 操作记录" })).getByLabelText("需要处理")).toBeInTheDocument();
  });

  it("requires a clean worktree before merge and explains the disabled confirmation", async () => {
    const dirtySnapshot = {
      ...snapshot,
      branches: [
        ...snapshot.branches,
        { refName: "refs/heads/feature/dirty", name: "feature/dirty", kind: "local", oid: "111111111111", current: false, upstream: null, upstreamRef: null },
      ],
    } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(dirtySnapshot);
    render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "合并分支…" }));
    const dialog = screen.getByRole("dialog", { name: "合并分支" });
    expect(within(dialog).getByText("开始合并前请先提交或清理工作区更改。")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "合并到 main" })).toBeDisabled();
    expect(api.mergeBranch).not.toHaveBeenCalled();
  });

  it("continues a resolved merge and confirms abort while restoring focus", async () => {
    const conflicted = {
      ...snapshot,
      mergeInProgress: true,
      changes: [{ path: "src/conflict.ts", originalPath: null, status: "!", staged: false, conflict: true, conflictKind: "bothModified" }],
    } satisfies GitSnapshot;
    const resolved = {
      ...conflicted,
      changes: [{ path: "src/conflict.ts", originalPath: null, status: "M", staged: true, conflict: false }],
    } satisfies GitSnapshot;
    const completed = { ...snapshot, changes: [], mergeInProgress: false } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(conflicted);
    api.resolveConflict.mockResolvedValueOnce(resolved);
    api.continueMerge.mockResolvedValueOnce(completed);
    const view = render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("合并未完成");
    expect(screen.getByRole("button", { name: "暂存全部更改" })).toBeDisabled();
    const resolveTrigger = screen.getByRole("button", { name: "解决冲突 src/conflict.ts" });
    expect(resolveTrigger).toHaveTextContent("解决");
    expect(resolveTrigger.querySelector('[data-icon="mergeConflict"]')).toBeInTheDocument();
    resolveTrigger.focus();
    fireEvent.click(resolveTrigger);
    await screen.findByRole("dialog", { name: "解决合并冲突" });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(resolveTrigger).toHaveFocus());
    fireEvent.click(resolveTrigger);
    const resolver = await screen.findByRole("dialog", { name: "解决合并冲突" });
    fireEvent.click(within(resolver).getByRole("button", { name: "采用当前" }));
    await waitFor(() => expect(api.resolveConflict).toHaveBeenCalledWith("D:/work/project", "src/conflict.ts", { type: "useCurrent" }));
    await waitFor(() => expect(resolver).toHaveAttribute("data-state", "closing"));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "解决合并冲突" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "继续合并" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "继续合并" }));
    await waitFor(() => expect(api.continueMerge).toHaveBeenCalledWith("D:/work/project"));
    expect(screen.queryByText("合并未完成")).not.toBeInTheDocument();

    view.unmount();
    api.snapshot.mockResolvedValueOnce(conflicted);
    api.abortMerge.mockResolvedValueOnce(completed);
    render(<GitPane blockId="git-2" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("合并未完成");
    const abort = screen.getByRole("button", { name: "中止合并" });
    fireEvent.click(abort);
    const confirmation = screen.getByRole("dialog", { name: "中止合并" });
    expect(within(confirmation).getByText(/可能放弃已经完成的冲突解决编辑/)).toBeInTheDocument();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "中止合并" })).not.toBeInTheDocument();
    await waitFor(() => expect(abort).toHaveFocus());
    fireEvent.click(abort);
    fireEvent.click(within(screen.getByRole("dialog", { name: "中止合并" })).getByRole("button", { name: "确认中止" }));
    await waitFor(() => expect(api.abortMerge).toHaveBeenCalledWith("D:/work/project"));
  });

  it("records sync partial success without losing the pulled snapshot", async () => {
    const pulled = { ...snapshot, repositoryName: "pulled-project", head: { ...snapshot.head, behind: 0 } };
    api.pull.mockResolvedValueOnce(pulled);
    api.push.mockRejectedValueOnce({ code: "gitCommandFailed", message: "https://alice:p%40ss@example.com/repo denied" });
    api.snapshot.mockResolvedValueOnce(snapshot).mockResolvedValueOnce(pulled);
    render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "同步" }));
    expect(await screen.findByText("pulled-project")).toBeInTheDocument();
    await waitFor(() => expect(api.snapshot).toHaveBeenCalledTimes(2));

    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "操作记录" }));
    const log = screen.getByRole("dialog", { name: "Git 操作记录" });
    expect(within(log).getByText("同步")).toBeInTheDocument();
    expect(within(log).getByText(/Pull 已完成.*Push 失败/)).toBeInTheDocument();
    expect(log).not.toHaveTextContent("alice");
    expect(log).not.toHaveTextContent("p%40ss");
    expect(log).toHaveTextContent("https://***@example.com/repo denied");
  });

  it("dispatches exactly one tracked network action from a clean aggregate state", async () => {
    const ahead = { ...snapshot, changes: [], head: { ...snapshot.head, ahead: 2, behind: 0 } } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(ahead);
    api.push.mockResolvedValueOnce({ ...ahead, head: { ...ahead.head, ahead: 0 } });
    const view = render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "推送 2 个提交" }));
    await waitFor(() => expect(api.push).toHaveBeenCalledWith("D:/work/project", null));
    expect(api.pull).not.toHaveBeenCalled();

    view.unmount();
    vi.clearAllMocks();
    const behind = { ...snapshot, changes: [], head: { ...snapshot.head, ahead: 0, behind: 3 } } satisfies GitSnapshot;
    api.available.mockResolvedValue(true);
    api.snapshot.mockResolvedValueOnce(behind);
    api.pull.mockResolvedValueOnce({ ...behind, head: { ...behind.head, behind: 0 } });
    render(<GitPane blockId="git-2" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "拉取 3 个提交" }));
    await waitFor(() => expect(api.pull).toHaveBeenCalledWith("D:/work/project"));
    expect(api.push).not.toHaveBeenCalled();
  });

  it("publishes a clean untracked branch directly or opens the existing remote chooser", async () => {
    const untracked = {
      ...snapshot,
      changes: [],
      head: { ...snapshot.head, upstream: null, ahead: 0, behind: 0 },
      branches: snapshot.branches.map((branch) => ({ ...branch, upstream: null, upstreamRef: null })),
    } satisfies GitSnapshot;
    api.snapshot.mockResolvedValueOnce(untracked);
    api.push.mockResolvedValueOnce({ ...untracked, head: { ...untracked.head, upstream: "origin/main" } });
    const view = render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "发布到 origin" }));
    await waitFor(() => expect(api.push).toHaveBeenCalledWith("D:/work/project", "origin"));

    view.unmount();
    vi.clearAllMocks();
    api.available.mockResolvedValue(true);
    api.snapshot.mockResolvedValueOnce({ ...untracked, remotes: ["origin", "mirror"] });
    render(<GitPane blockId="git-2" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "发布分支…" }));
    expect(screen.getByRole("dialog", { name: "发布分支" })).toBeInTheDocument();
    expect(api.push).not.toHaveBeenCalled();
  });

  it("shows running and duration states and bounds the in-memory operation log to 20 records", async () => {
    const pendingPush = deferred<GitSnapshot>();
    api.push.mockReturnValueOnce(pendingPush.promise);
    render(<GitPane blockId="git-1" target={{ type: "local", path: "D:/work/project" }} visible onTargetChange={vi.fn()}/>);
    await screen.findByText("project");

    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "推送" }));
    const aggregate = screen.getByRole("button", { name: "正在推送…" });
    expect(aggregate).toHaveAttribute("aria-busy", "true");
    expect(aggregate.querySelector('[data-icon="sync"]')).toBeInTheDocument();
    const refresh = screen.getByRole("button", { name: "刷新 Git 状态" });
    expect(refresh).toBeDisabled();
    expect(refresh).not.toHaveAttribute("data-updating");
    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "操作记录" }));
    expect(within(screen.getByRole("dialog", { name: "Git 操作记录" })).getByLabelText("进行中")).toBeInTheDocument();
    pendingPush.resolve(snapshot);
    await waitFor(() => expect(within(screen.getByRole("dialog", { name: "Git 操作记录" })).getByLabelText("成功")).toBeInTheDocument());
    expect(screen.getByRole("dialog", { name: "Git 操作记录" })).toHaveTextContent(/\d+ ms/);
    fireEvent.keyDown(document, { key: "Escape" });

    for (let index = 0; index < 20; index += 1) {
      fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
      fireEvent.click(screen.getByRole("menuitem", { name: "推送" }));
      await waitFor(() => expect(api.push).toHaveBeenCalledTimes(index + 2));
    }
    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "操作记录" }));
    expect(within(screen.getByRole("dialog", { name: "Git 操作记录" })).getAllByRole("listitem")).toHaveLength(20);
  }, 10_000);

  it("routes remote snapshots and mutations through the owned Git session", async () => {
    const remoteSnapshot = {
      ...snapshot,
      repositoryPath: "/srv/project",
      branches: [
        ...snapshot.branches,
        { refName: "refs/remotes/origin/feature/remote", name: "origin/feature/remote", kind: "remote" as const, oid: "123456789abc", current: false, upstream: null, upstreamRef: null },
      ],
    };
    const onRepositoryOpened = vi.fn();
    api.remote.mockResolvedValue(remoteSnapshot);
    api.remoteCommitFiles.mockResolvedValue([{ path: "src/remote.ts", originalPath: null, status: "M" }]);
    api.remoteCommitFileDiff.mockResolvedValue({
      commitOid: "abcdef012345",
      parentOid: "1111111111111111111111111111111111111111",
      path: "src/remote.ts",
      originalPath: null,
      status: "M",
      before: { kind: "text", content: "remote parent\n", size: 14, mode: 0o100644 },
      after: { kind: "text", content: "remote commit\n", size: 14, mode: 0o100644 },
    });
    render(<GitPane
      blockId="git-remote"
      target={{ type: "remote", profileId: "profile-1", path: "/srv/project" }}
      runtime={{ sessionId: "git-session", status: "connected", hostKeyPrompt: null, notice: "", connectionProgress: null, stale: false }}
      visible
      onTargetChange={vi.fn()}
      onRepositoryOpened={onRepositoryOpened}
    />);
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "snapshot", path: "/srv/project" }));
    const stagedChange = await screen.findByRole("button", { name: "预览已暂存更改 src/staged.ts" });
    fireEvent.click(stagedChange);
    expect(api.remoteChangeDiff).not.toHaveBeenCalled();
    fireEvent.click(stagedChange);
    await waitFor(() => expect(api.remoteChangeDiff).toHaveBeenCalledWith("git-session", "profile-1", "/srv/project", "src/staged.ts", true));
    fireEvent.click(screen.getByRole("button", { name: "关闭" }));
    fireEvent.contextMenu(stagedChange, { clientX: 30, clientY: 40 });
    fireEvent.click(screen.getByRole("menuitem", { name: "取消暂存" }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "unstage", repository: "/srv/project", paths: ["src/staged.ts"] }));
    fireEvent.click(await screen.findByRole("button", { name: "刷新 Git 状态" }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "fetch", repository: "/srv/project" }));
    fireEvent.click(screen.getByRole("button", { name: "切换分支，当前 main" }));
    fireEvent.click(screen.getByRole("option", { name: /origin\/feature\/remote/ }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "trackRemoteBranch", repository: "/srv/project", refName: "refs/remotes/origin/feature/remote" }));
    fireEvent.click(await screen.findByRole("button", { name: "暂存 src/new.ts" }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "stage", repository: "/srv/project", paths: ["src/new.ts"] }));
    fireEvent.contextMenu(screen.getByRole("button", { name: "预览工作区更改 src/new.ts" }), { clientX: 30, clientY: 40 });
    fireEvent.click(screen.getByRole("menuitem", { name: "抛弃更改" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "抛弃 1 个文件的更改？" })).getByRole("button", { name: "确认抛弃 1 个更改" }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "discard", repository: "/srv/project", paths: ["src/new.ts"] }));
    fireEvent.click(screen.getByRole("button", { name: "图表" }));
    fireEvent.click(screen.getByRole("button", { name: /feat: initial/ }));
    await waitFor(() => expect(api.remoteCommitFiles).toHaveBeenCalledWith("git-session", "profile-1", "/srv/project", "abcdef012345"));
    fireEvent.click(await screen.findByRole("button", { name: "预览提交 abcdef0 的文件更改 src/remote.ts" }));
    await waitFor(() => expect(api.remoteCommitFileDiff).toHaveBeenCalledWith("git-session", "profile-1", "/srv/project", "abcdef012345", "src/remote.ts"));
    fireEvent.click(screen.getByRole("button", { name: "关闭" }));
    fireEvent.click(screen.getByRole("button", { name: "Git 仓库操作" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "拉取" }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", { type: "pull", repository: "/srv/project" }));
    expect(api.snapshot).not.toHaveBeenCalled();
    expect(onRepositoryOpened).toHaveBeenCalledOnce();
    expect(onRepositoryOpened).toHaveBeenCalledWith({ type: "remote", profileId: "profile-1", path: "/srv/project" });
  });

  it("routes the aggregate push action through the owned remote Git session", async () => {
    const remoteAhead = {
      ...snapshot,
      repositoryPath: "/srv/project",
      changes: [],
      head: { ...snapshot.head, ahead: 1, behind: 0 },
    } satisfies GitSnapshot;
    api.remote.mockResolvedValue(remoteAhead);
    render(<GitPane
      blockId="git-remote"
      target={{ type: "remote", profileId: "profile-1", path: "/srv/project" }}
      runtime={{ sessionId: "git-session", status: "connected", hostKeyPrompt: null, notice: "", connectionProgress: null, stale: false }}
      visible
      onTargetChange={vi.fn()}
    />);
    await screen.findByText("project");
    fireEvent.click(screen.getByRole("button", { name: "推送 1 个提交" }));
    await waitFor(() => expect(api.remote).toHaveBeenCalledWith("git-session", "profile-1", {
      type: "push",
      repository: "/srv/project",
      remote: null,
    }));
    expect(api.push).not.toHaveBeenCalled();
  });
});
