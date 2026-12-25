// Isolated smoke test for the already-shipped desktop's Tauri remote bridge.
// This module is copied into the historical Git export by the test harness.
import { invoke } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { accessProof, rememberAccess } from "./server/accessIdentity";
import { pauseData, resumeData } from "./server/dataAccess";
import { api, configureRuntimeApi, RequestError } from "./server/http";
import { closeAllSessions, closeSession, control, openSocket, SCREEN_STATE } from "./server/sessionTransport";

interface Fixture {
  endpoint: string;
  password: string;
  masterPassword: string;
  cwd: string;
  path: string;
}

const delay = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));
async function until(check: () => boolean) {
  const start = performance.now();
  while (!check()) {
    if (performance.now() - start > 20000) throw Error("timeout");
    await delay(20);
  }
}

export async function verifyRemote() {
  const fixture: Fixture = JSON.parse(await invoke("qterm_bench", { data: { event: "fixture" } }));
  if (!/^http:\/\/localhost:\d+$/.test(fixture.endpoint)) throw Error("Expected loopback fixture");
  const runtimeId = crypto.randomUUID();
  const runtimeKey = "legacy-probe:local";
  const terminal = new Terminal({ cols: 90, rows: 30, scrollback: 8000 });
  const surface = document.createElement("div");
  surface.style.cssText = "position:fixed;inset:0;z-index:9999;background:black";
  document.body.appendChild(surface);
  terminal.open(surface);
  const shown = (line: string) => {
    const b = terminal.buffer.active;
    return Array.from({ length: terminal.rows }, (_, row) =>
      b.getLine(b.baseY + row)?.translateToString(true).trim()).includes(line);
  };
  let restored = false;
  let bytes = 0;
  let stage = "connect";
  function onScreen(event: Event) {
    const detail = (event as CustomEvent).detail;
    if (detail.runtimeKey !== runtimeKey) return;
    if (detail.phase === "start") {
      restored = false;
      bytes = 0;
      terminal.resize(detail.columns, detail.rows);
    }
    if (detail.phase === "end") restored = true;
  }
  async function attach(sessionId?: string) {
    restored = false;
    const connection = await openSocket(sessionId ? "/runtime/attach" : "/local/sessions",
      sessionId ? { version: 2, runtimeKey, sessionId } : {
        version: 1, runtimeKey, columns: 90, rows: 30, initialDirectory: fixture.cwd, osc7Enabled: true,
      },
      () => {},
      (data, consumed) => {
        if (!restored) bytes += data.length;
        terminal.write(data, consumed);
      });
    await until(() => restored);
    return connection.sessionId;
  }
  window.addEventListener(SCREEN_STATE, onScreen);
  try {
    const { apiBase } = await invoke<{ apiBase: string }>("remote_runtime_connect", {
      endpoint: fixture.endpoint, runtimeId,
    });
    configureRuntimeApi(apiBase);
    stage = "login";
    const reply = await api<{ accessKey: string }>("/login", "POST", {
      password: fixture.password, clientId: accessProof().clientId,
    });
    if (!reply.accessKey) throw Error("no access");
    rememberAccess(reply.accessKey);
    const unlock = () => api("/terminal-lock/unlock", "POST", { masterPassword: fixture.masterPassword });
    stage = "unlock";
    await unlock();
    resumeData();
    stage = "files";
    await api("/workspace");
    const file = await api<{ revision: string }>("/local/files/read", "POST", { path: fixture.path });
    await api("/local/files/write", "POST", {
      path: fixture.path, expectedRevision: file.revision, content: "legacy-write\n",
    });
    stage = "open";
    await api("/settings/terminal", "PUT", { historyFreeBashEnabled: false });
    const id = await attach();
    const write = (value: string) => control(id, new TextEncoder().encode(value));
    stage = "echo";
    write("set QTERM_CHECK=legacy\recho %QTERM_CHECK%-before\r");
    await until(() => shown("legacy-before"));
    stage = "lock";
    await api("/terminal-lock/lock", "POST");
    pauseData();
    closeAllSessions();
    terminal.reset();
    await unlock();
    resumeData();
    stage = "inventory";
    const inventory = await api<{ sessionId: string }[]>("/runtime/sessions");
    if (!inventory.some(s => s.sessionId === id)) throw Error("missing session");
    stage = "restore";
    if (await attach(id) !== id) throw Error("replaced");
    await until(() => shown("legacy-before"));
    if (bytes < 2) throw Error("missing snapshot");
    stage = "continued input";
    control(id, { type: "resize", columns: 92, rows: 30 });
    write("echo %QTERM_CHECK%-after\r");
    await until(() => shown("legacy-after"));
    stage = "close";
    await closeSession(id);
    await api("/logout", "POST");
    await invoke("qterm_bench", { data: { event: "remote-verified", snapshotBytes: bytes } });
  } catch (error) {
    // Report only the failed step and HTTP status. Raw errors can include URLs.
    throw Error("Legacy remote " + stage + (error instanceof RequestError ? " " + error.status : ""));
  } finally {
    window.removeEventListener(SCREEN_STATE, onScreen);
    closeAllSessions();
    rememberAccess("");
    terminal.dispose();
    surface.remove();
    await invoke("remote_runtime_disconnect", { runtimeId });
  }
}
