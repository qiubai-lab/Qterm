import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

const fontThemes = new Map<number, Extension>();

export function editorFontTheme(size: number): Extension {
  let theme = fontThemes.get(size);
  if (!theme) {
    theme = EditorView.theme({ ".cm-scroller": { fontSize: `${size}px` } });
    fontThemes.set(size, theme);
  }
  return theme;
}
