import { useCallback, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import type { FileEntry } from "@qterm/services/files";
import { currentFileBrowserFontSize, fileBrowserRowHeight, subscribeFileBrowserFontSize } from "./fileBrowserFontSize";
import { FILE_LIST_PADDING, FILE_VIRTUAL_FALLBACK_ROWS, FILE_VIRTUAL_OVERSCAN, fileListAnchor, fileVirtualRange } from "./fileBrowserModel";

const currentRowHeight = () => fileBrowserRowHeight(currentFileBrowserFontSize());

export function useFileListViewport(entryCount: number, showingList: boolean) {
  const listScroll = useRef<HTMLDivElement>(null);
  const rowHeight = useSyncExternalStore(subscribeFileBrowserFontSize, currentRowHeight);
  const previousHeight = useRef(rowHeight);
  const lastScrollTop = useRef(0);
  const previewPosition = useRef<{ top: number; rowHeight: number } | null>(null);
  const [virtualRange, setVirtualRange] = useState({ start: 0, end: FILE_VIRTUAL_FALLBACK_ROWS + FILE_VIRTUAL_OVERSCAN });

  const updateVirtualRange = useCallback((container: HTMLElement) => {
    lastScrollTop.current = container.scrollTop;
    const next = fileVirtualRange(container.scrollTop, container.clientHeight, entryCount, rowHeight);
    setVirtualRange(current => current.start === next.start && current.end === next.end ? current : next);
  }, [entryCount, rowHeight]);

  const readAnchor = useCallback((entries: FileEntry[]) =>
    listScroll.current ? fileListAnchor(listScroll.current.scrollTop, entries, currentRowHeight()) : null, []);

  function rememberPreviewPosition() {
    previewPosition.current = { top: listScroll.current?.scrollTop ?? 0, rowHeight };
  }

  useLayoutEffect(() => {
    const container = listScroll.current;
    if (!showingList || !container) return;
    const saved = previewPosition.current;
    const oldHeight = saved?.rowHeight ?? previousHeight.current;
    // The browser may already have clamped scrollTop to the shorter list.
    const top = saved?.top ?? lastScrollTop.current;
    if (saved || oldHeight !== rowHeight) {
      // Keep the same file at the top even when its row changed size during preview.
      container.scrollTop = top <= FILE_LIST_PADDING ? top : FILE_LIST_PADDING + (top - FILE_LIST_PADDING) * (rowHeight / oldHeight);
    }
    previousHeight.current = rowHeight;
    previewPosition.current = null;
    const update = () => updateVirtualRange(container);
    update();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(update);
    observer.observe(container);
    return () => observer.disconnect();
  }, [rowHeight, showingList, updateVirtualRange]);

  return { listScroll, rowHeight, virtualRange, updateVirtualRange, readAnchor, rememberPreviewPosition };
}
