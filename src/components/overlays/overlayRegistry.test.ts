import { afterEach, expect, it, vi } from "vitest";
import { measureAppOverlays, observeAppOverlays } from "./overlayRegistry";

afterEach(() => { document.body.innerHTML = ""; vi.restoreAllMocks(); });
function panel(kind = "floating", top = 20) {
  const element = document.createElement("div"); element.dataset.appOverlay = kind;
  element.style.cssText = "border-top-left-radius:12px;background:rgb(25,27,31)";
  vi.spyOn(element, "getBoundingClientRect").mockReturnValue(new DOMRect(20, top, 300, 150));
  document.body.append(element); return element;
}

it("registers any feature by contract and retains closing painted but inert/aria-hidden panels", () => {
  const element = panel(); element.inert = true; element.setAttribute("aria-hidden", "true");
  expect(measureAppOverlays()).toHaveLength(1);
  element.style.display = "none"; expect(measureAppOverlays()).toEqual([]);
  element.style.display = "block"; element.style.opacity = "0";
  expect(measureAppOverlays()).toEqual([]);
});

it("tracks new and removed portals without rescanning the document on every frame", async () => {
  const registry = observeAppOverlays();
  const element = panel(); await Promise.resolve();
  const query = vi.spyOn(document, "querySelectorAll");
  expect(registry.measure()).toHaveLength(1); expect(registry.measure()).toHaveLength(1);
  expect(query).not.toHaveBeenCalled();
  element.remove(); await Promise.resolve(); expect(registry.measure()).toEqual([]);
  registry.dispose();
});
