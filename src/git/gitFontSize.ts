import { createPanelFontSizeStore } from "../lib/panelFontSize";

export {
  DEFAULT_PANEL_FONT_SIZE as DEFAULT_GIT_FONT_SIZE,
  MAX_PANEL_FONT_SIZE as MAX_GIT_FONT_SIZE,
  MIN_PANEL_FONT_SIZE as MIN_GIT_FONT_SIZE,
  validPanelFontSize as validGitFontSize,
} from "../lib/panelFontSize";

export const {
  current: currentGitFontSize,
  commit: commitGitFontSize,
  subscribe: subscribeGitFontSize,
} = createPanelFontSizeStore("--git-font-size");
