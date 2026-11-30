import { hasWorkspaceRuntime } from "../../lib/runtime/environment";
/* eslint-disable react-refresh/only-export-components -- provider and hook form one app boundary. */
import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";

import { getSettings, type AppTheme } from "@qterm/services/settings";
import { setNativeWindowTheme } from "../../lib/tauri/window";
import { commitTerminalFontSize } from "../../terminal/terminalFontSize";
import { commitFileBrowserFontSize } from "../../files/fileBrowserFontSize";
import { refreshTerminalThemes } from "../../terminal/terminalTheme";
import { resolveAppTheme } from "./themePreset";

interface AppThemeContextValue {
  theme: AppTheme;
  persistedTheme: AppTheme;
  previewTheme: (theme: AppTheme) => void;
  commitTheme: (theme: AppTheme) => void;
  restoreTheme: () => void;
}

const AppThemeContext = createContext<AppThemeContextValue | null>(null);

export function currentDocumentTheme(): AppTheme {
  return resolveAppTheme(document.documentElement.dataset.theme);
}

export function applyAppTheme(theme: AppTheme): void {
  document.documentElement.dataset.theme = theme;
  refreshTerminalThemes();
  void setNativeWindowTheme(theme)?.catch(() => undefined);
}

export async function bootstrapAppTheme(): Promise<AppTheme> {
  const appearance = hasWorkspaceRuntime()
    ? await getSettings().then(snapshot => snapshot.appearance).catch(() => undefined)
    : undefined;
  const theme = resolveAppTheme(appearance?.theme);
  commitTerminalFontSize(appearance?.terminalFontSize);
  commitFileBrowserFontSize(appearance?.fileBrowserFontSize);
  applyAppTheme(theme);
  return theme;
}

export function AppThemeProvider({ children }: { children: ReactNode }) {
  const initialTheme = currentDocumentTheme();
  const [theme, setTheme] = useState<AppTheme>(initialTheme);
  const [persistedTheme, setPersistedTheme] = useState<AppTheme>(initialTheme);

  const previewTheme = useCallback((next: AppTheme) => {
    setTheme(next);
    applyAppTheme(next);
  }, []);

  const commitTheme = useCallback((next: AppTheme) => {
    setPersistedTheme(next);
    setTheme(next);
    applyAppTheme(next);
  }, []);

  const restoreTheme = useCallback(() => {
    setTheme(persistedTheme);
    applyAppTheme(persistedTheme);
  }, [persistedTheme]);

  const value = useMemo(() => ({ theme, persistedTheme, previewTheme, commitTheme, restoreTheme }), [commitTheme, persistedTheme, previewTheme, restoreTheme, theme]);
  return <AppThemeContext.Provider value={value}>{children}</AppThemeContext.Provider>;
}

export function useAppTheme(): AppThemeContextValue {
  const context = useContext(AppThemeContext);
  if (!context) throw new Error("AppThemeProvider is missing");
  return context;
}
