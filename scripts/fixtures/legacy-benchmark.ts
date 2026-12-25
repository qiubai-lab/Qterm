// Copied into the historical src/ by build-legacy-benchmark.py only.
import { invoke } from "@tauri-apps/api/core";
import type { Terminal } from "@xterm/xterm";
import type { TerminalView } from "./terminal/terminalView";
import type { LayoutNode, Workspace } from "./workspace/model";
import type { WorkspaceAction } from "./workspace/reducer";

declare global {
  var __legacy: {
    hydrated: boolean;
    activeWorkspace: Workspace;
    dispatch: (action: WorkspaceAction) => void;
  };
  var __live: Map<string, TerminalView> | undefined;
  var __mark: (() => void) | undefined;
}

const delay = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));
const next = () => new Promise<number>(resolve => requestAnimationFrame(resolve));
const state = () => globalThis.__legacy;
const all = () => Array.from(globalThis.__live?.values() ?? []);
const visible = () => all().filter(v => v.element.isConnected && v.element.getBoundingClientRect().width > 0);
let paints = 0;

function current() {
  const id = state().activeWorkspace.activeBlockId;
  return visible().find(v => v.element.closest<HTMLElement>("[data-layout-block]")?.dataset.layoutBlock === id)
    ?? visible()[0];
}

function leaves(node: LayoutNode): string[] {
  return node.type === "split" ? [...leaves(node.first), ...leaves(node.second)] : [node.blockId];
}

function screen(t: Terminal) {
  const b = t.buffer.active;
  return Array.from({ length: t.rows }, (_, i) => b.getLine(i + b.baseY)?.translateToString(true) ?? "").join("");
}

async function ready(n: number) {
  const start = performance.now();
  while (performance.now() - start < 15000) {
    if (state()?.hydrated && visible().length === n && visible().every(v => screen(v.terminal).includes(">"))) {
      return;
    }
    await delay(15);
  }
  throw Error("Expected " + n + " visible panes, saw " + visible().length + "/" + all().length);
}

function emit(data: Record<string, unknown> | null) {
  return invoke<string>("qterm_bench", { data });
}

function echo(t: Terminal, text: string, expected: string) {
  return new Promise<number>((resolve, reject) => {
    const timeout = setTimeout(() => {
      disposable.dispose();
      reject(Error("echo timeout"));
    }, 6000);
    const disposable = t.onRender(() => {
      const end = performance.now();
      if (screen(t).includes(expected)) {
        disposable.dispose();
        clearTimeout(timeout);
        resolve(Math.round(1000 * (end - start)));
      }
    });
    const start = performance.now();
    t.input(text, true);
  });
}

function split(n: number) {
  const { dispatch, activeWorkspace: w } = state();
  for (const blockId of leaves(w.layout)) {
    dispatch({
      type: "splitBlock",
      workspaceId: w.id,
      blockId,
      splitId: crypto.randomUUID(),
      newBlockId: crypto.randomUUID(),
      direction: n === 4 ? "vertical" : "horizontal",
    });
  }
}

async function interactive(n: number) {
  const t = current().terminal;
  const echoUs: number[] = [];
  const paintIntervalsUs: number[] = [];
  for (let round = 0; round < 4; round++) {
    let marker = "qq" + n + "a" + round;
    await echo(t, "echo " + marker, marker);
    for (let i = 0; i < 16; i++) {
      marker += "x";
      echoUs.push(await echo(t, "x", marker));
    }
    t.input("\r", true);
  }
  await delay(150);
  const { dispatch, activeWorkspace: w } = state();
  const resize = (ratio: number) => {
    if (w.layout.type !== "split") throw Error("Missing split");
    dispatch({ type: "resizeSplit", workspaceId: w.id, splitId: w.layout.id, ratio });
  };
  let last = performance.now();
  for (let tick = 0; tick < 125; tick++) {
    if (n > 1) resize(0.5 + 0.08 * Math.sin(tick * Math.PI / 30));
    if (tick % 4 === 0) t.input(tick % 32 === 0 ? "echo " : tick % 32 === 28 ? "\r" : "q", true);
    await next();
    const now = performance.now();
    if (tick >= 5) paintIntervalsUs.push(Math.round(1000 * (now - last)));
    last = now;
  }
  if (n > 1) resize(0.5);
  await emit({ event: "interactive", visible: n, echoUs, paintIntervalsUs });
}

async function twentySessions() {
  for (let i = 0; i < 10; i++) {
    const previous = state().activeWorkspace.id;
    if (i > 0) {
      state().dispatch({ type: "addWorkspace" });
      const start = performance.now();
      while (state().activeWorkspace.id === previous) {
        if (performance.now() - start > 10000) throw Error("tab add failed");
        await delay(12);
      }
      await ready(1);
    }
    split(2);
    await ready(2);
  }
}

async function measure() {
  const mode = await emit(null);
  if (mode === "gallery") {
    const { markOnboardingSeen } = await import("./onboarding/onboardingState");
    markOnboardingSeen("desktop");
    await ready(1);
    const { captureGallery } = await import("./legacy-gallery");
    await captureGallery(split, ready);
    await emit({ event: "finish" });
    return;
  }
  await ready(1);
  if (mode === "remote") {
    const { verifyRemote } = await import("./legacy-remote");
    await verifyRemote();
    await emit({ event: "finish" });
    return;
  }
  await emit({ event: "ready" });
  await echo(current().terminal, "echo qtermbench\r", "qtermbench");
  if (mode === "idle") {
    for (const n of [1, 20]) {
      if (n > 1) await twentySessions();
      await delay(1600);
      const before = paints;
      await emit({ event: "idle-start", sessions: n });
      await delay(60000);
      await emit({ event: "idle-end", sessions: n, paints: paints - before });
      await delay(1000);
    }
  } else {
    for (const n of [1, 2, 4, 8]) {
      if (n > 1) {
        split(n);
        await ready(n);
      }
      await delay(400);
      if (n !== 2) await interactive(n);
    }
  }
  await delay(800);
  await emit({ event: "finish" });
}

globalThis.__mark = () => { paints++; };
measure().catch(e => { void emit({ event: "failed", description: String(e).slice(0, 128) }); });
