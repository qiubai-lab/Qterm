import { Compartment, type Extension } from "@codemirror/state";
import { ViewPlugin } from "@codemirror/view";

import { editorFontTheme } from "../../editor/editorFontTheme";
import { currentGitFontSize, subscribeGitFontSize } from "../gitFontSize";

const font = new Compartment();
const watchFont = ViewPlugin.define(view => ({
  destroy: subscribeGitFontSize(() => {
    view.dispatch({ effects: font.reconfigure(editorFontTheme(currentGitFontSize())) });
  }),
}));

export function gitDiffFont(): Extension {
  return [font.of(editorFontTheme(currentGitFontSize())), watchFont];
}
