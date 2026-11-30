import { createPanelFontSizeStore } from "../lib/panelFontSize";

export {
  DEFAULT_PANEL_FONT_SIZE as DEFAULT_FILE_BROWSER_FONT_SIZE,
  MAX_PANEL_FONT_SIZE as MAX_FILE_BROWSER_FONT_SIZE,
  MIN_PANEL_FONT_SIZE as MIN_FILE_BROWSER_FONT_SIZE,
  validPanelFontSize as validFileBrowserFontSize,
} from "../lib/panelFontSize";

export const {
  current: currentFileBrowserFontSize,
  commit: commitFileBrowserFontSize,
  subscribe: subscribeFileBrowserFontSize,
} = createPanelFontSizeStore("--file-browser-font-size");

export function fileBrowserRowHeight(fontSize: number) {
  return Math.max(27, fontSize + 16);
}
