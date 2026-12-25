import { EditorView } from "@codemirror/view";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

import type { GitConflictDetail } from "@qterm/services/git";
import { GitConflictResolver } from "./GitConflictResolver";
import { commitGitFontSize } from "./gitFontSize";

afterEach(() => { cleanup(); commitGitFontSize(undefined); });

it("scales incoming, current, base and result together and retains the unsaved result", async () => {
  const version = { kind: "text", content: "source\n", size: 7, mode: 0o100644 } as const;
  const path = "note.txt";
  const detail: GitConflictDetail = {
    path, kind: "bothModified", base: version, current: version, incoming: { ...version, content: "incoming\n" },
    result: { ...version, revision: "r1" }, editable: true, unsupportedReason: null,
  };
  const { container } = render(<GitConflictResolver
    repositoryName="repo" initialPath={path}
    conflicts={[{ path, originalPath: null, status: "!", conflict: true, staged: false, conflictKind: "bothModified" }]}
    onLoad={async () => detail} onResolve={vi.fn()} onClose={vi.fn()}/>);
  const result = EditorView.findFromDOM(await screen.findByRole("textbox", { name: "冲突结果编辑器" }, { timeout: 4000 }))!;
  fireEvent.click(screen.getByRole("button", { name: "显示 Base" }));
  await waitFor(() => expect(container.querySelectorAll(".cm-scroller")).toHaveLength(4));
  const scrollers = [...container.querySelectorAll(".cm-scroller")];
  for (const element of scrollers) expect(getComputedStyle(element).fontSize).toBe("11px");
  act(() => result.dispatch({ changes: { from: 0, insert: "draft " }, selection: { anchor: 0, head: 5 } }));
  const draft = result.state;
  act(() => commitGitFontSize(20));
  for (const element of scrollers) {
    expect(element).toBeInTheDocument();
    expect(getComputedStyle(element).fontSize).toBe("20px");
  }
  expect(result.state.doc).toBe(draft.doc);
  expect(result.state.selection.eq(draft.selection)).toBe(true);
  expect(screen.getByRole("button", { name: "保存并标记已解决" })).toBeEnabled();
});
