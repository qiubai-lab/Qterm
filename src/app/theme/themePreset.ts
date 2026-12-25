import type { AppTheme } from "@qterm/services/settings";

export const DEFAULT_APP_THEME: AppTheme = "cyberpunk";

export function resolveAppTheme(value: unknown): AppTheme {
  return value === "dark" || value === "light" || value === "cyberpunk" ? value : DEFAULT_APP_THEME;
}
