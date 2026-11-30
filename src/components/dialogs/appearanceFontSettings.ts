import { currentFileBrowserFontSize, DEFAULT_FILE_BROWSER_FONT_SIZE, MAX_FILE_BROWSER_FONT_SIZE, MIN_FILE_BROWSER_FONT_SIZE, validFileBrowserFontSize } from "../../files/fileBrowserFontSize";
import { currentGitFontSize, DEFAULT_GIT_FONT_SIZE, MAX_GIT_FONT_SIZE, MIN_GIT_FONT_SIZE, validGitFontSize } from "../../git/gitFontSize";
import { currentTerminalFontSize, DEFAULT_TERMINAL_FONT_SIZE, MAX_TERMINAL_FONT_SIZE, MIN_TERMINAL_FONT_SIZE, validTerminalFontSize } from "../../terminal/terminalFontSize";

export const fontFields = ["terminalFontSize", "fileBrowserFontSize", "gitFontSize"] as const;
export type FontField = typeof fontFields[number];
export type AppearanceFontDrafts = Record<FontField, string>;

export const fontOptions = {
  terminalFontSize: {
    name: "终端", label: "终端字号", icon: "terminal",
    min: MIN_TERMINAL_FONT_SIZE, max: MAX_TERMINAL_FONT_SIZE, fallback: DEFAULT_TERMINAL_FONT_SIZE,
    current: currentTerminalFontSize, valid: validTerminalFontSize,
  },
  fileBrowserFontSize: {
    name: "文件管理", label: "文件管理字号", icon: "files",
    min: MIN_FILE_BROWSER_FONT_SIZE, max: MAX_FILE_BROWSER_FONT_SIZE, fallback: DEFAULT_FILE_BROWSER_FONT_SIZE,
    current: currentFileBrowserFontSize, valid: validFileBrowserFontSize,
  },
  gitFontSize: {
    name: "Git", label: "Git 字号", icon: "git",
    min: MIN_GIT_FONT_SIZE, max: MAX_GIT_FONT_SIZE, fallback: DEFAULT_GIT_FONT_SIZE,
    current: currentGitFontSize, valid: validGitFontSize,
  },
} as const;

export function savedFontDrafts(): AppearanceFontDrafts {
  return {
    terminalFontSize: String(currentTerminalFontSize()),
    fileBrowserFontSize: String(currentFileBrowserFontSize()),
    gitFontSize: String(currentGitFontSize()),
  };
}

export function validFontDrafts(drafts: AppearanceFontDrafts) {
  return fontFields.every(field => fontOptions[field].valid(Number(drafts[field])));
}

export function changedFontSizes(drafts: AppearanceFontDrafts) {
  const changes: Partial<Record<FontField, number>> = {};
  for (const field of fontFields) {
    const size = Number(drafts[field]);
    if (size !== fontOptions[field].current()) changes[field] = size;
  }
  return changes;
}

