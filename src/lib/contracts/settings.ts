export type AppTheme = "dark" | "light" | "cyberpunk";
export interface AppearanceSettings {
  theme: AppTheme;
  terminalFontSize?: number;
  fileBrowserFontSize?: number;
  gitFontSize?: number;
}

export type GetSettings = () => Promise<{ appearance: AppearanceSettings }>;
