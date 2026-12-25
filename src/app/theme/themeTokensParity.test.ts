import { describe, expect, it } from "vitest";
import fixture from "../../../scripts/fixtures/theme-tokens.json";
// @ts-expect-error Vitest runs in Node; the frontend type config intentionally omits Node declarations.
import { readFileSync } from "node:fs";

const CSS_SOURCES = {
  dark: readFileSync("src/app/styles/themes/dark.css", "utf8") as string,
  light: readFileSync("src/app/styles/themes/light.css", "utf8") as string,
  cyberpunk: readFileSync("src/app/styles/themes/cyberpunk.css", "utf8") as string,
} as const;

function parseCssVars(content: string): Map<string, string> {
  const raw = new Map<string, string>();
  for (const match of content.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    raw.set(match[1].toLowerCase(), match[2].trim().toLowerCase());
  }
  const resolve = (name: string, seen = new Set<string>()): string => {
    const value = raw.get(name);
    if (!value) return "";
    const ref = value.match(/^var\((--[a-z0-9-]+)\)$/i);
    if (!ref || seen.has(name)) return value;
    seen.add(name);
    return resolve(ref[1].toLowerCase(), seen);
  };
  const resolved = new Map<string, string>();
  for (const key of raw.keys()) {
    resolved.set(key, resolve(key));
  }
  return resolved;
}

const ANSI_VARS = [
  "--terminal-ansi-black",
  "--terminal-ansi-red",
  "--terminal-ansi-green",
  "--terminal-ansi-yellow",
  "--terminal-ansi-blue",
  "--terminal-ansi-magenta",
  "--terminal-ansi-cyan",
  "--terminal-ansi-white",
  "--terminal-ansi-bright-black",
  "--terminal-ansi-bright-red",
  "--terminal-ansi-bright-green",
  "--terminal-ansi-bright-yellow",
  "--terminal-ansi-bright-blue",
  "--terminal-ansi-bright-magenta",
  "--terminal-ansi-bright-cyan",
  "--terminal-ansi-bright-white",
] as const;

describe("shared theme token parity", () => {
  it.each(["dark", "light", "cyberpunk"] as const)(
    "matches %s CSS theme tokens with scripts/fixtures/theme-tokens.json",
    (name) => {
      const vars = parseCssVars(CSS_SOURCES[name]);
      const tokens = fixture.themes[name];
      const checks: [string, string][] = [
        ["--chrome", tokens.chrome],
        ["--canvas", tokens.canvas],
        ["--surface", tokens.surface],
        ["--raised", tokens.raised],
        ["--hover", tokens.hover],
        ["--border", tokens.border],
        ["--subtle", tokens.subtle],
        ["--text", tokens.text],
        ["--text-strong", tokens.textStrong],
        ["--text-disabled", tokens.textDisabled],
        ["--muted", tokens.muted],
        ["--dim", tokens.dim],
        ["--icon", tokens.icon],
        ["--accent", tokens.accent],
        ["--accent-bg", tokens.accentBg],
        ["--accent-contrast", tokens.accentContrast],
        ["--signature", tokens.signature],
        ["--signature-contrast", tokens.signatureContrast],
        ["--primary-action", tokens.primaryAction],
        ["--primary-action-contrast", tokens.primaryActionContrast],
        ["--danger", tokens.danger],
        ["--danger-bg", tokens.dangerBg],
        ["--warning", tokens.warning],
        ["--warning-bg", tokens.warningBg],
        ["--focus", tokens.focus],
        ["--block-border-active", tokens.blockBorderActive],
        ["--terminal-foreground", tokens.foreground],
        ["--terminal-cursor", tokens.cursor],
        ["--terminal-selection", tokens.selection],
      ];
      for (const [cssVar, expected] of checks) {
        expect(vars.get(cssVar), `${name} ${cssVar}`).toBe(expected.toLowerCase());
      }
      tokens.gitGraphLanes.forEach((lane, index) => {
        expect(vars.get(`--git-graph-lane-${index + 1}`), `${name} lane ${index + 1}`).toBe(
          lane.toLowerCase(),
        );
      });
      ANSI_VARS.forEach((cssVar, index) => {
        expect(vars.get(cssVar), `${name} ${cssVar}`).toBe(tokens.ansi[index].toLowerCase());
      });
    },
  );
});
