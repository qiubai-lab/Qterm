import { afterEach, describe, expect, it, vi } from "vitest";

import { isExternalHttpUrl, openExternalHttpUrl } from "./externalUrl";

afterEach(() => vi.restoreAllMocks());

describe("external URL policy", () => {
  it.each([
    "https://example.com/docs",
    "http://127.0.0.1:8080/path?query=yes#section",
  ])("accepts an absolute web URL: %s", (url) => {
    expect(isExternalHttpUrl(url)).toBe(true);
  });

  it.each([
    "./README.md",
    "example.com/docs",
    "javascript:alert(1)",
    "file:///etc/passwd",
    "ssh://example.com",
    "https://",
  ])("rejects a non-web or malformed target: %s", (url) => {
    expect(isExternalHttpUrl(url)).toBe(false);
  });

  it("opens an isolated tab for a valid web URL", async () => {

    const open = vi.spyOn(window, "open").mockReturnValue(null);
    await expect(openExternalHttpUrl("https://example.com/docs")).resolves.toBe(true);
    expect(open).toHaveBeenCalledExactlyOnceWith("https://example.com/docs", "_blank", "noopener,noreferrer");
  });

  it("rejects an invalid target without invoking window.open", async () => {
    const open = vi.spyOn(window, "open").mockImplementation(() => null);

    await expect(openExternalHttpUrl("file:///etc/passwd")).resolves.toBe(false);
    expect(open).not.toHaveBeenCalled();
  });
});
