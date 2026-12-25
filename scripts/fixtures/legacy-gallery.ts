// Render the original workbench with synthetic data under a private profile.
import { invoke } from "@tauri-apps/api/core";
import { applyAppTheme } from "./app/theme/AppThemeProvider";
import { createProfile } from "./lib/tauri/profiles";
import { openTerminalSearch } from "./terminal/terminalViewRegistry";
import type { useWorkspace } from "./workspace/WorkspaceProvider";

declare global {
  var __probeWorkspace: ReturnType<typeof useWorkspace>;
  var __probeLock: (unlocked: boolean) => Promise<void>;
}

const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));
const workspace = () => globalThis.__probeWorkspace;
const active = () => workspace().activeWorkspace.activeBlockId;

async function snapshot(name: string) {
  for (const theme of ["cyberpunk", "dark", "light"] as const) {
    applyAppTheme(theme);
    await pause(400);
    await invoke("qterm_bench", { data: { event: "capture", name, theme } });
    await pause(800);
  }
}

async function waitFor(check: () => boolean, stage: string) {
  for (let i = 0; i < 120; i++) {
    if (check()) return;
    await pause(75);
  }
  throw Error("Expected gallery stage " + stage);
}

export async function captureGallery(split: (n: number) => void, ready: (n: number) => Promise<void>) {
  const fixture = JSON.parse(await invoke<string>("qterm_bench", { data: { event: "fixture" } }));
  const profile = (name: string, port: number) => createProfile({
    name, host: "127.0.0.1", port, username: "fixture", authPreference: "manual",
    credentialId: null, groupId: null, jumpProfileIds: [],
  });
  const pending = await profile("连接测试", fixture.stall);
  const target = await profile("SSH 验证", fixture.port);
  const terminal = [...globalThis.__live!.values()].find(view => view.element.isConnected)!.terminal;
  terminal.input("set QTERM_PROBE=native\recho %QTERM_PROBE%-ready\r", true);
  await pause(600);
  await snapshot("single");
  openTerminalSearch(active());
  const selector = 'input[aria-label="搜索内容"]';
  await waitFor(() => !!document.querySelector(selector), "search");
  const input = document.querySelector<HTMLInputElement>(selector)!;
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "native-ready");
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await snapshot("search");
  document.querySelector<HTMLButtonElement>('button[aria-label="关闭搜索"]')!.click();
  await pause(400);
  split(2);
  await ready(2);
  split(4);
  await ready(4);
  await snapshot("split");
  const { id, activeBlockId: block } = workspace().activeWorkspace;
  for (const p of [pending, target]) {
    await workspace().selectBlockTarget(id, block, p.id);
    await workspace().connectBlock(block, p, { method: "password", password: fixture.password });
    if (p === pending) {
      await waitFor(() => workspace().runtimes[block]?.status === "connecting", "connecting");
      await snapshot("connecting");
      await workspace().disconnectBlock(block);
    } else {
      await waitFor(() => !!workspace().runtimes[block]?.hostKeyPrompt, "host-key");
      await snapshot("verify");
      await workspace().rejectBlockHostKey(block);
    }
  }
  await pause(600);
  // This tests the visual cover only. No vault or user credentials are loaded.
  await globalThis.__probeLock(false);
  await snapshot("lock");
}
