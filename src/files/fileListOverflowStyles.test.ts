import { describe, expect, it } from "vitest";

import { readCssBundle } from "../test/css";

const styles = readCssBundle("src/app/app.css");

function declarations(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return styles.match(new RegExp(`(?:^|}|,)\\s*${escaped}\\s*\\{([^}]*)\\}`))?.[1] ?? "";
}

describe("file list horizontal overflow styles", () => {
  it("extends headers and row selection surfaces across the scrollable column width", () => {
    expect(declarations(".file-browser-content")).toContain("--file-list-min-width:calc(39.8em + 16px)");
    expect(declarations(".file-browser-columns,.file-list")).toContain("width:100%;min-width:var(--file-list-min-width)");
    expect(styles).toContain("@container file-directory (max-width:44em){.file-browser-content{--file-list-min-width:calc(35em + 16px)}");
    expect(styles).toContain("@container file-directory (max-width:36.6em){.file-browser-content{--file-list-min-width:calc(21.8em + 16px)}");
    expect(styles).toContain(".file-modified-column{display:none}");
    expect(styles).toContain("@container file-directory (max-width:23.4em){.file-browser-content{--file-list-min-width:0px}");
    expect(styles).toContain(".file-size-column{display:none}");
    expect(styles).toContain(".file-list>.file-row{width:100%");
    expect(styles).toContain(".file-list-virtual>.file-row{position:absolute;top:0;left:3px;width:calc(100% - 6px)");
    expect(declarations(".file-name>span")).toContain("text-overflow:ellipsis");
  });

  it("scales filenames, metadata, column captions and icons inside the directory viewport", () => {
    expect(declarations(".file-browser-scroll-area")).toContain("container:file-directory / inline-size");
    expect(declarations(".file-browser-scroll-area")).toContain("font-size:calc(var(--file-browser-font-size, 11px) - 1px)");
    expect(declarations(".file-name")).toContain("font-size:var(--file-browser-font-size, 11px)");
    expect(declarations(".file-name svg")).toContain("width:calc(1em + 3px);height:calc(1em + 3px)");
    expect(declarations(".file-browser-columns>:is(.file-browser-sort-button,.file-browser-column-label)")).toContain("font-size:calc(1em - 1px)");
    expect(declarations(".file-list>.file-row")).toContain("min-height:var(--file-row-height)");
  });
});
