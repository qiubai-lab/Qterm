export const DEFAULT_PANEL_FONT_SIZE = 11;
export const MIN_PANEL_FONT_SIZE = 10;
export const MAX_PANEL_FONT_SIZE = 20;

export function validPanelFontSize(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value)
    && value >= MIN_PANEL_FONT_SIZE && value <= MAX_PANEL_FONT_SIZE;
}

export function createPanelFontSizeStore(cssProperty: string) {
  let size = DEFAULT_PANEL_FONT_SIZE;
  const listeners = new Set<() => void>();

  function commit(value: number | undefined) {
    const next = validPanelFontSize(value) ? value : DEFAULT_PANEL_FONT_SIZE;
    document.documentElement.style.setProperty(cssProperty, `${next}px`);
    if (size === next) return;
    size = next;
    listeners.forEach(listener => listener());
  }

  function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => { listeners.delete(listener); };
  }

  return { current: () => size, commit, subscribe };
}
