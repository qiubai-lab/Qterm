import { commitFileBrowserFontSize } from "../../files/fileBrowserFontSize";
import { commitGitFontSize } from "../../git/gitFontSize";
import type { AppearanceSettings } from "../../lib/tauri/settings";
import { commitTerminalFontSize } from "../../terminal/terminalFontSize";

export function applySavedFontSizes(appearance?: AppearanceSettings) {
  commitTerminalFontSize(appearance?.terminalFontSize);
  commitFileBrowserFontSize(appearance?.fileBrowserFontSize);
  commitGitFontSize(appearance?.gitFontSize);
}
