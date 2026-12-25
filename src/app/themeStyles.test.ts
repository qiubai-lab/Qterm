// @ts-expect-error Vitest runs in Node; the frontend type config intentionally omits Node declarations.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { readCssBundle } from "../test/css";

const theme = readFileSync("src/app/styles/themes/dark.css", "utf8");
const lightTheme = readFileSync("src/app/styles/themes/light.css", "utf8");
const cyberpunkTheme = readFileSync("src/app/styles/themes/cyberpunk.css", "utf8");
const lightOverrides = readFileSync("src/app/styles/themes/lightOverrides.css", "utf8");
const styles = readCssBundle("src/app/app.css");
const terminalPanel = readFileSync("src/terminal/TerminalPanel.tsx", "utf8");
const terminalChrome = readFileSync("src/terminal/terminalChrome.css", "utf8");
const terminalSurface = readFileSync("src/terminal/terminalSurface.css", "utf8");
const shell = readFileSync("src/app/styles/shell.css", "utf8");
const fileBrowser = readFileSync("src/files/fileBrowser.css", "utf8");
const network = readFileSync("src/network/network.css", "utf8");
const accessibilityOverrides = readFileSync("src/app/styles/lateOverrides.css", "utf8");
const editorHighlightStyle = readFileSync("src/editor/editorHighlightStyle.ts", "utf8");

describe("application theme contract", () => {
  it("defines shared semantic tokens for CSS and imperative renderers", () => {
    for (const token of [
      "--chrome", "--canvas", "--surface", "--raised", "--text", "--muted", "--accent", "--danger", "--focus",
      "--signature", "--signature-contrast", "--primary-action", "--primary-action-contrast", "--menu-text", "--menu-secondary-text", "--menu-disabled-text", "--menu-hover-background", "--menu-hover-text", "--navigation-accent", "--navigation-accent-bg", "--selection-marker", "--selection-surface", "--warning", "--warning-bg",
      "--shell-material", "--chrome-material", "--rail-material", "--workspace-material", "--floating-material", "--floating-border", "--floating-shadow",
      "--brand-plate-background", "--brand-plate-border", "--brand-plate-shadow", "--file-browser-chrome-background",
      "--text-strong", "--text-disabled", "--icon", "--icon-hover", "--control-hover",
      "--chrome-action-hover", "--chrome-action-pressed", "--chrome-action-border",
      "--block-border", "--block-border-active", "--block-header-background", "--block-header-active-background", "--block-active-endpoint-text",
      "--block-active-ring", "--block-active-inset", "--block-active-shadow", "--block-active-surface-shadow", "--block-active-indicator-shadow",
      "--workspace-tab-active-border", "--workspace-tab-active-background", "--workspace-tab-active-shadow", "--workspace-tab-active-text",
      "--workspace-tab-hover-border", "--workspace-tab-hover-background",
      "--scrollbar-track", "--scrollbar-thumb",
      "--git-graph-lane-1", "--git-graph-lane-2", "--git-graph-lane-3", "--git-graph-lane-4", "--git-graph-lane-5", "--git-graph-lane-6",
      "--terminal-background", "--terminal-foreground", "--terminal-cursor", "--terminal-selection",
      "--terminal-ansi-red", "--terminal-ansi-yellow", "--terminal-ansi-blue", "--terminal-ansi-magenta", "--terminal-ansi-cyan", "--terminal-ansi-white",
      "--file-active-surface", "--file-active-marker", "--file-selection-surface", "--file-selection-foreground", "--file-selection-secondary-foreground", "--file-selection-marker",
      "--editor-background", "--editor-foreground", "--editor-gutter-background", "--editor-active-line", "--editor-selection", "--editor-selection-foreground", "--editor-selection-marker",
      "--editor-syntax-meta", "--editor-syntax-keyword", "--editor-syntax-atom", "--editor-syntax-literal", "--editor-syntax-string", "--editor-syntax-regexp", "--editor-syntax-definition", "--editor-syntax-local", "--editor-syntax-type", "--editor-syntax-class", "--editor-syntax-special", "--editor-syntax-property", "--editor-syntax-comment", "--editor-syntax-invalid",
    ]) {
      expect(theme).toContain(`${token}:`);
      expect(lightTheme).toContain(`${token}:`);
      expect(cyberpunkTheme).toContain(`${token}:`);
    }
  });

  it("uses a calmer, brighter syntax palette on the dark editor", () => {
    const background = tokenHex(theme, "--editor-background");
    expect(contrastRatio(tokenHex(theme, "--editor-foreground"), background), "editor foreground contrast").toBeGreaterThanOrEqual(14);
    expect(contrastRatio(tokenHex(theme, "--editor-gutter-foreground"), tokenHex(theme, "--editor-gutter-background")), "editor gutter contrast").toBeGreaterThanOrEqual(4.5);
    for (const token of [
      "--editor-syntax-meta", "--editor-syntax-keyword", "--editor-syntax-atom", "--editor-syntax-literal", "--editor-syntax-string", "--editor-syntax-regexp", "--editor-syntax-definition", "--editor-syntax-local", "--editor-syntax-type", "--editor-syntax-class", "--editor-syntax-special", "--editor-syntax-property", "--editor-syntax-comment", "--editor-syntax-invalid",
    ]) {
      expect(contrastRatio(tokenHex(theme, token), background), `${token} contrast`).toBeGreaterThanOrEqual(4.5);
      expect(editorHighlightStyle).toContain(`var(${token})`);
    }
    expect(hexChroma(tokenHex(theme, "--editor-syntax-definition")), "definition color saturation proxy").toBeLessThanOrEqual(64);
    expect(tokenHex(theme, "--editor-syntax-definition")).not.toBe("#0000ff");
    expect(tokenHex(theme, "--editor-syntax-property")).not.toBe("#0000cc");
  });

  it("keeps disabled context-menu copy readable across every theme", () => {
    for (const [name, preset] of [["dark", theme], ["light", lightTheme], ["cyberpunk", cyberpunkTheme]] as const) {
      expect(tokenValue(preset, "--menu-text"), `${name} menu text`).toBe("var(--text)");
      expect(tokenValue(preset, "--menu-secondary-text"), `${name} menu secondary`).toBe("var(--dim)");
      expect(contrastRatio(
        tokenHex(preset, "--menu-disabled-text"),
        tokenHex(preset, "--raised"),
      ), `${name} disabled menu contrast`).toBeGreaterThanOrEqual(4.5);
      expect(tokenValue(preset, "--menu-hover-background"), `${name} menu hover background`).toBe("var(--primary-action)");
      expect(tokenValue(preset, "--menu-hover-text"), `${name} menu hover text`).toBe("var(--primary-action-contrast)");
    }
  });

  it("keeps workbench text and terminal edges on cross-theme semantic roles", () => {
    expect(terminalSurface).toContain("background:var(--scrollbar-track)");
    expect(terminalSurface).not.toContain("#050607");
    expect(terminalChrome).toContain("border:1px solid var(--block-border)");
    expect(terminalChrome).toContain("background:var(--block-header-background)");
    expect(terminalChrome).toContain("color:var(--text-strong)");
    expect(terminalChrome).toContain("color:var(--icon)");
    expect(shell).toContain("color:var(--text-strong)");
    expect(fileBrowser).toContain("color:var(--text)");
    expect(fileBrowser).toContain("color:var(--dim)");
    expect(network).toContain("color:var(--text)");
    expect(network).toContain("color:var(--muted)");
  });

  it("keeps every Light workbench text role readable on the base surface", () => {
    const surface = tokenHex(lightTheme, "--surface");
    for (const token of ["--text", "--text-strong", "--muted", "--dim", "--text-disabled", "--icon"]) {
      expect(contrastRatio(tokenHex(lightTheme, token), surface), `${token} contrast`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("keeps Light typography calm while preserving an ordered readable hierarchy", () => {
    const surface = tokenHex(lightTheme, "--surface");
    const hierarchy = ["--text-strong", "--text", "--muted", "--dim"].map((token) => contrastRatio(tokenHex(lightTheme, token), surface));
    expect(hierarchy[0]).toBeGreaterThan(hierarchy[1]);
    expect(hierarchy[1]).toBeGreaterThan(hierarchy[2]);
    expect(hierarchy[2]).toBeGreaterThan(hierarchy[3]);
    expect(hierarchy[0], "strong text should avoid near-black contrast").toBeLessThanOrEqual(15.5);
    expect(hierarchy[1], "ordinary text should avoid near-black contrast").toBeLessThanOrEqual(13);
    expect(contrastRatio(tokenHex(lightTheme, "--terminal-foreground"), tokenHex(lightTheme, "--editor-background")), "terminal foreground contrast").toBeLessThanOrEqual(13);
    expect(contrastRatio(tokenHex(lightTheme, "--editor-foreground"), tokenHex(lightTheme, "--editor-background")), "editor foreground contrast").toBeLessThanOrEqual(13);
  });

  it("gives the theme-owned active outline to the moving indicator only", () => {
    expect(contrastRatio(tokenHex(lightTheme, "--block-border-active"), tokenHex(lightTheme, "--surface")), "Light active outline contrast").toBeGreaterThanOrEqual(4.5);
    expect(terminalChrome).not.toMatch(/\.terminal-block\.active[^}]+(?:border-color|box-shadow)/);
    expect(accessibilityOverrides).not.toMatch(/\.terminal-block\.active\s*\{[^}]*(?:border-color|box-shadow)/);
    expect(terminalChrome).toMatch(/\.active-block-indicator[^}]+border:1px solid var\(--block-border-active\)/);
    expect(terminalChrome).toMatch(/\.active-block-indicator[^}]+box-shadow:var\(--block-active-indicator-shadow\)/);
    expect(terminalChrome).toMatch(/\.terminal-block\.active \.terminal-target\[data-remote="true"\]\[data-status="connected"\] \.terminal-target-endpoint[^}]+color:var\(--block-active-endpoint-text\)/);
    expect(terminalSurface).toMatch(/\.terminal-block\.active \.connection-route-progress\.connected \.connection-route-endpoint[^}]+color:var\(--block-active-endpoint-text\)/);
    expect(shell).toMatch(/\.workspace-tab-selection[^}]+border:1px solid var\(--workspace-tab-active-border\)[^}]+background:var\(--workspace-tab-active-background\)[^}]+box-shadow:var\(--workspace-tab-active-shadow\)/);
  });

  it("keeps Light selection shadows inside clipped workbench clearances", () => {
    expect(tokenValue(lightTheme, "--workspace-tab-active-shadow")).not.toContain("#0003");
    expect(tokenValue(lightTheme, "--workspace-tab-active-shadow")).not.toMatch(/0\s+3px\s+10px/);
    expect(tokenValue(lightTheme, "--block-active-surface-shadow")).not.toMatch(/0\s+0\s+(?:14|18)px/);
    expect(tokenValue(lightTheme, "--block-active-indicator-shadow")).not.toMatch(/0\s+0\s+(?:14|18)px/);
    expect(tokenValue(theme, "--workspace-tab-active-shadow")).toContain("0 3px 10px #0003");
    expect(tokenValue(theme, "--block-active-indicator-shadow")).toContain("0 0 18px var(--block-active-shadow)");
  });

  it("keeps Light action and warning labels readable on their control surfaces", () => {
    expect(contrastRatio(tokenHex(lightTheme, "--accent-contrast"), tokenHex(lightTheme, "--accent")), "primary button contrast").toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(tokenHex(lightTheme, "--text"), tokenHex(lightTheme, "--control-bg")), "secondary button contrast").toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(tokenHex(lightTheme, "--danger"), tokenHex(lightTheme, "--danger-bg")), "failure notice contrast").toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(tokenHex(lightTheme, "--warning"), tokenHex(lightTheme, "--warning-bg")), "warning tag contrast").toBeGreaterThanOrEqual(4.5);
  });

  it("gives compact chrome actions a dedicated cross-theme emphasis contract", () => {
    expect(tokenValue(theme, "--chrome-action-hover")).not.toBe(tokenValue(theme, "--control-hover"));
    expect(tokenValue(lightTheme, "--chrome-action-hover")).not.toBe(tokenValue(lightTheme, "--control-hover"));
    expect(tokenValue(lightTheme, "--workspace-tab-hover-background")).not.toBe(tokenValue(lightTheme, "--hover"));
    expect(tokenValue(theme, "--chrome-action-hover")).not.toBe(tokenValue(theme, "--chrome-action-pressed"));
    expect(tokenValue(lightTheme, "--chrome-action-hover")).not.toBe(tokenValue(lightTheme, "--chrome-action-pressed"));
    expect(shell).toMatch(/\.new-workspace-tab\.ui-icon-button:hover:not\(:disabled\)[^}]+border-color:var\(--chrome-action-border\)[^}]+background:var\(--chrome-action-hover\)/);
    expect(shell).toMatch(/\.workspace-tab-close\.ui-icon-button:hover:not\(:disabled\)[^}]+color:var\(--danger\)[^}]+background:var\(--danger-bg\)/);
    expect(shell).toMatch(/\.workspace-tab:hover:not\(\.selected\)[^}]+border-color:var\(--workspace-tab-hover-border\)[^}]+background:var\(--workspace-tab-hover-background\)/);
    expect(shell).toMatch(/\.window-controls button:not\(\.window-close\):not\(\.window-pin\[aria-pressed="true"\]\):hover[^}]+border-color:var\(--chrome-action-border\)[^}]+background:var\(--chrome-action-hover\)/);
    expect(shell).not.toMatch(/\.window-controls[^}]+box-shadow:inset/);
    expect(shell).not.toMatch(/\.window-controls button:active[^}]+transform:/);
    expect(shell).toMatch(/\.window-controls button:not\(\.window-close\):not\(\.window-pin\[aria-pressed="true"\]\):active[^}]+background:var\(--chrome-action-pressed\)/);
    expect(shell).toMatch(/\.window-controls \.window-close:hover[^}]+var\(--danger\)[^}]+var\(--danger-bg\)/);
  });

  it("keeps accessibility fallbacks theme-neutral", () => {
    expect(accessibilityOverrides).toContain("prefers-reduced-transparency:reduce");
    expect(accessibilityOverrides).toContain("background:var(--block-header-background)");
    expect(accessibilityOverrides).toContain("background:var(--surface)");
    expect(accessibilityOverrides).toMatch(/prefers-reduced-transparency:reduce[\s\S]*\.connection-context-menu,[^}]+background:var\(--raised\)/);
    expect(accessibilityOverrides).toMatch(/prefers-contrast:more[\s\S]*\.connection-context-menu,[^}]+background:var\(--raised\)/);
    expect(accessibilityOverrides).not.toContain("#050708");
  });

  it("keeps xterm palette ownership outside the terminal component", () => {
    expect(terminalPanel).toContain('from "./terminalTheme"');
    expect(terminalPanel).not.toMatch(/#[0-9a-f]{6,8}/i);
  });

  it("makes CodeMirror consume editor semantic tokens", () => {
    expect(styles).toContain(".file-code-editor .cm-editor{height:100%;color:var(--editor-foreground);background:var(--editor-background)");
    expect(styles).toContain(".file-code-editor .cm-activeLine{background:var(--editor-active-line)}");
    expect(styles).toContain(".file-code-editor .cm-selectionBackground{background:var(--editor-selection)!important;box-shadow:none}");
    expect(styles).toContain(".file-code-editor .cm-content::selection,.file-code-editor .cm-content ::selection{color:var(--editor-selection-foreground)}");
    expect(fileBrowser).toContain(".file-row:hover,.file-row:focus-visible{color:var(--text-strong);background:var(--file-active-surface)");
    expect(fileBrowser).toContain("box-shadow:inset 2px 0 color-mix(in srgb,var(--file-active-marker) 72%,transparent)");
    expect(fileBrowser).toContain(".file-row[data-selected]{background:var(--file-selection-surface);box-shadow:inset 0 0 0 1px var(--file-selection-marker)}");
    expect(fileBrowser).toContain(".file-row[data-selected] .file-name{color:var(--file-selection-foreground)}");
    expect(fileBrowser).toContain(".file-row[data-selected] .file-name small,.file-row[data-selected]>span:not(:first-child){color:var(--file-selection-secondary-foreground)}");
    expect(lightOverrides).toContain(':root[data-theme="light"] .file-row:hover');
    expect(lightOverrides).toContain('background:var(--file-active-surface)');
    expect(lightOverrides).toContain(':root[data-theme="light"] .file-row[data-selected]');
    expect(lightOverrides).toContain('background:var(--file-selection-surface)');
  });

  it("isolates legacy Light compatibility selectors behind the theme root", () => {
    expect(lightOverrides).toContain('Transitional compatibility for legacy feature rules');
    expect(lightOverrides.match(/:root\[data-theme="light"\]/g)?.length).toBeGreaterThan(30);
    expect(lightOverrides).not.toMatch(/(^|\n)\.(?!settings-theme-preview)[^{]+\{/);
  });

});

function tokenHex(css: string, token: string): string {
  const value = css.match(new RegExp(`${token}:\\s*(#[0-9a-f]{6})`, "i"))?.[1];
  if (!value) throw new Error(`Missing solid color for ${token}`);
  return value;
}

function tokenValue(css: string, token: string): string {
  const value = css.match(new RegExp(`${token}:\\s*([^;]+);`, "i"))?.[1].trim();
  if (!value) throw new Error(`Missing value for ${token}`);
  return value;
}

function contrastRatio(first: string, second: string): number {
  const [lighter, darker] = [relativeLuminance(first), relativeLuminance(second)].sort((a, b) => b - a);
  return (lighter + 0.05) / (darker + 0.05);
}

function relativeLuminance(hex: string): number {
  const channels = [1, 3, 5].map((offset) => Number.parseInt(hex.slice(offset, offset + 2), 16) / 255)
    .map((value) => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function hexChroma(hex: string): number {
  const channels = [1, 3, 5].map((offset) => Number.parseInt(hex.slice(offset, offset + 2), 16));
  return Math.max(...channels) - Math.min(...channels);
}
