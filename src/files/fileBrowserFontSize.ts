export const DEFAULT_FILE_BROWSER_FONT_SIZE = 11;
export const MIN_FILE_BROWSER_FONT_SIZE = 10;
export const MAX_FILE_BROWSER_FONT_SIZE = 20;

let committed = DEFAULT_FILE_BROWSER_FONT_SIZE;
const listeners = new Set<() => void>();

export function validFileBrowserFontSize(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value)
    && value >= MIN_FILE_BROWSER_FONT_SIZE && value <= MAX_FILE_BROWSER_FONT_SIZE;
}

export function fileBrowserRowHeight(fontSize: number) {
  return Math.max(27, fontSize + 16);
}

export function currentFileBrowserFontSize() {
  return committed;
}

export function commitFileBrowserFontSize(value: number | undefined) {
  const size = validFileBrowserFontSize(value) ? value : DEFAULT_FILE_BROWSER_FONT_SIZE;
  document.documentElement.style.setProperty("--file-browser-font-size", `${size}px`);
  if (committed === size) return;
  committed = size;
  listeners.forEach(listener => listener());
}

export function subscribeFileBrowserFontSize(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
