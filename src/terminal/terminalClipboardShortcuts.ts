import { currentDesktopPlatform } from "../lib/platform";
import type { Terminal } from "@xterm/xterm";

export type { TerminalClipboardInput } from "../lib/contracts/sessions";

export type ClipboardPlatform = "mac" | "windows" | "linux";

export function bindTerminalClipboardEvents(element: HTMLElement, inputEnabled: boolean, paste: (event: ClipboardEvent) => Promise<void>): () => void {
  // Capture browser paste before xterm consumes the same text a second time.
  const onPaste = (event: Event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    if (inputEnabled) void paste(event as ClipboardEvent);
  };
  element.addEventListener("paste", onPaste, true);
  return () => element.removeEventListener("paste", onPaste, true);
}

export function terminalClipboardPlatform(): ClipboardPlatform {
  const platform = currentDesktopPlatform();
  return platform === "macos" ? "mac" : platform;
}

export function handleClipboardShortcut(event: KeyboardEvent, platform: ClipboardPlatform, terminal: Terminal, inputEnabled: boolean, copy: () => Promise<void>, paste?: () => Promise<void>): boolean {
  if (event.type !== "keydown" || event.altKey) return true;
  const key = event.key.toLowerCase();
  const macShortcut = platform === "mac" && event.metaKey && !event.ctrlKey;
  const terminalShortcut = platform !== "mac" && event.ctrlKey && event.shiftKey && !event.metaKey;
  const windowsDesktopShortcut = platform === "windows" && event.ctrlKey && !event.shiftKey && !event.metaKey;
  if (key === "c" && terminal.hasSelection() && (macShortcut || terminalShortcut || windowsDesktopShortcut)) {
    event.preventDefault();
    event.stopPropagation();
    void copy();
    return false;
  }
  if (key === "v" && inputEnabled && (macShortcut || terminalShortcut || windowsDesktopShortcut)) {
    // Without Clipboard API access, let the browser dispatch a paste event.
    if (!paste) return false;
    event.preventDefault();
    event.stopPropagation();
    void paste();
    return false;
  }
  return true;
}

