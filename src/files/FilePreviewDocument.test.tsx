import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import { afterEach, describe, expect, it, vi } from "vitest";

import { FilePreviewDocument, type FilePreviewState } from "./FilePreviewDocument";
import { commitFileBrowserFontSize } from "./fileBrowserFontSize";

const basePreview: FilePreviewState = {
  entry: { name: "notes.txt", path: "/tmp/notes.txt", isDirectory: false, isSymlink: false, size: 20, modifiedAt: null, permissionMode: null },
  kind: "text",
  mode: "preview",
  loading: false,
  error: "",
  content: "Qterm line\nsecond qterm",
  original: "Qterm line\nsecond qterm",
  revision: "1",
  imageUrl: "",
};

describe("FilePreviewDocument search", () => {
  afterEach(() => { cleanup(); commitFileBrowserFontSize(undefined); });

  it.each(["preview", "edit"] as const)("resizes an open source file in %s mode while keeping text and selection", async mode => {
    const view = renderDocument({ ...basePreview, mode });
    await waitFor(() => expect(view.container.querySelector(".cm-content")).toBeInTheDocument());
    const editor = EditorView.findFromDOM(view.container.querySelector(".cm-content")!)!;
    expect(getComputedStyle(editor.scrollDOM).fontSize).toBe("13px");
    if (mode === "edit") act(() => editor.dispatch({ changes: { from: 0, insert: "draft " } }));
    act(() => editor.dispatch({ selection: { anchor: 1, head: 5 } }));
    const before = editor.state;

    act(() => commitFileBrowserFontSize(20));
    expect(parseFloat(getComputedStyle(editor.scrollDOM).fontSize)).toBeCloseTo(13 * 20 / 11);
    expect(EditorView.findFromDOM(view.container.querySelector(".cm-content")!)).toBe(editor);
    expect(editor.state.doc).toBe(before.doc);
    expect(editor.state.selection.eq(before.selection)).toBe(true);
  });

  it("opens one controlled search UI from Ctrl+F and cycles matches", async () => {
    const view = renderDocument(basePreview);
    await waitFor(() => expect(view.container.querySelector(".cm-content")).toBeInTheDocument());

    fireEvent.keyDown(view.container.querySelector(".cm-content")!, { key: "f", ctrlKey: true });
    const input = screen.getByRole("searchbox", { name: "搜索内容" });
    expect(input).toHaveFocus();
    expect(view.container.querySelector(".cm-panels")).not.toBeInTheDocument();

    fireEvent.change(input, { target: { value: "qterm" } });
    await waitFor(() => expect(screen.getByText("1/2")).toBeInTheDocument());
    expect(view.container.querySelectorAll(".cm-file-search-match")).toHaveLength(2);
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("2/2")).toBeInTheDocument();
  });

  it("keeps the query across preview/edit mode changes and clears it on close", async () => {
    const view = renderDocument(basePreview);
    await waitFor(() => expect(view.container.querySelector(".cm-content")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "搜索当前文件" }));
    fireEvent.change(screen.getByRole("searchbox", { name: "搜索内容" }), { target: { value: "line" } });
    await waitFor(() => expect(screen.getByText("1/1")).toBeInTheDocument());

    view.rerender(documentNode({ ...basePreview, mode: "edit" }));
    expect(screen.getByRole("searchbox", { name: "搜索内容" })).toHaveValue("line");
    fireEvent.click(screen.getByRole("button", { name: "关闭搜索" }));
    await waitFor(() => expect(screen.queryByRole("search", { name: "搜索当前文件" })).not.toBeInTheDocument());
    expect(view.container.querySelector(".cm-file-search-match")).not.toBeInTheDocument();
  });

  it("marks experimental editor context separately from practical toolbar actions", () => {
    renderDocument({ ...basePreview, mode: "edit" });

    expect(screen.getByText("实验功能")).toHaveClass("file-experimental-badge");
    expect(screen.getByText("实验功能").closest(".file-preview-toolbar")).toHaveAttribute("data-mode", "edit");
    expect(screen.getByRole("button", { name: "搜索当前文件" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "取消" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "已保存" })).toBeInTheDocument();
  });
});

function renderDocument(preview: FilePreviewState) {
  return render(documentNode(preview));
}

function documentNode(preview: FilePreviewState) {
  return <FilePreviewDocument
    preview={preview}
    displayPath={preview.entry.path}
    dirty={false}
    saving={false}
    operationMessage=""
    onLeave={vi.fn()}
    onEdit={vi.fn()}
    onSave={vi.fn()}
    onContentChange={vi.fn()}
    onImageContextMenu={vi.fn()}
  />;
}
