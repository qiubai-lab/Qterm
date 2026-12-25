import { expect, it } from "vitest";
import { blockIds, findLeaf, moveTerminal, splitTerminal } from "./layout";
import type { LayoutLeaf } from "./model";

const web: LayoutLeaf = { type: "web", blockId: "web", profileId: "remote" };
const others: LayoutLeaf[] = [
  { type: "terminal", blockId: "terminal", profileId: null, restoreDirectory: null },
  { type: "files", blockId: "files", profileId: null, path: "/" },
  { type: "network", blockId: "network", profileId: null },
  { type: "git", blockId: "git", target: { type: "local", path: "/repo" } },
  { type: "web", blockId: "other-web", profileId: null },
];
it.each(others)("preserves both identities and connection state when moving a retired web leaf with $type", source => {
  const layout = splitTerminal(web, web.blockId, "horizontal", source, "original");
  for (const position of ["left", "right", "top", "bottom", "center"] as const) {
    const moved = moveTerminal(layout, source.blockId, web.blockId, position, "new-split");
    expect(blockIds(moved).sort()).toEqual([web.blockId, source.blockId].sort());
    expect(findLeaf(moved, web.blockId)).toBe(web);
    expect(findLeaf(moved, source.blockId)).toBe(source);
  }
});
