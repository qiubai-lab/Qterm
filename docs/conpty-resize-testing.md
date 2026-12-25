# Windows resize regression

Windows ConPTY emits full-screen repaint sequences after a resize. Resizing xterm on every drag event while independently throttling the backend can parse an old, taller repaint into a smaller viewport, creating duplicate scrollback. Pairing resize calls alone does not order the asynchronous repaint output.

`terminalLayout.ts` holds the Windows grid steady until measurements have been quiet for 120ms, drains bytes already queued in xterm, and then applies the final dimensions and schedules the backend resize. Unix/SSH layout remains immediate. This does not clear or deduplicate terminal output. The short settling interval is a UI scheduling policy, not a transport acknowledgment or a guarantee against arbitrarily delayed native output.

## Automated checks

Run the portable regression with real xterm's parser/buffer (no DOM renderer):

```powershell
pnpm exec vitest run src/terminal/terminalLayout.test.ts src/terminal/terminalLayout.conpty.test.ts src/terminal/resizeScheduler.test.ts src/terminal/TerminalPanel.test.tsx
```

Run the real Windows ConPTY probe from the repository root:

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --example conpty_resize_probe
node scripts/conpty-resize-probe.mjs current
node scripts/conpty-resize-probe.mjs fixed
```

The probe starts an isolated `cmd.exe /d`, uses the real system build number and portable-pty, delivers output to xterm with 60ms simulated channel latency, and repeatedly changes the viewport between 6 and 24 rows. `current` characterizes the previous scheduler and prints duplicates; `fixed` uses the production layout controller, asserts one welcome banner and preserved copyright text, checks settled dimensions, and executes a marker command to verify input still works. Both terminate their child shell. The watchdog scales with the requested interval and output latency.

`PROBE_OUTPUT_DELAY` overrides the channel delay in milliseconds; an optional third argument changes each drag step interval (default 16ms). `PROBE_TRACE=1` prints the synthetic session's raw output and resize requests. The native probe needs Windows and a debug example build; ordinary `pnpm check` does not launch native shells.

`PROBE_FIXTURE=scrollback` adds 40 long wrapped lines and two legitimate duplicate
lines before resizing. `PROBE_FIXTURE=live` runs 80 numbered PowerShell output
lines while both columns and rows change. `PROBE_EXECUTABLE` selects an isolated
probe executable; `runtimePath` reports the DLL actually loaded. `resizeApiReturns`
must not be confused with a native output boundary.

The current production workaround still fails at `fixed 140` with
`PROBE_OUTPUT_DELAY=200`. The [G0 native prototype](../native/conpty/README.md)
adds `ordered` mode, real native boundary counts and a framed consumer. That
mode requires the patched host; it is not connected to the Qterm application.

## Desktop check

In a fresh Windows local terminal, resize the window and split pane repeatedly in both axes. Existing output should not multiply; after pausing the terminal should fit within about 120ms plus scheduling/IPC time. Also check a long wrapped command, existing scrollback, switching workspaces, and typing after resizing. Native graphical dragging, renderer appearance, and macOS/Linux runtime behavior remain separate from the buffer-level automated checks.

## Native GPUI regression

Run on Windows from `desktop-gpui`, using the pinned desktop toolchain and a visible desktop.

```powershell
$env:QTERM_SMOKE_SCENE = "resize"
cargo run --locked -p qterm-desktop -- --smoke
Remove-Item Env:QTERM_SMOKE_SCENE
```

The probe dispatches commands in a temporary real window, captures the buffer through the native selection API and checks every sequence number. It writes 40 long lines, two identical rows, and 32 live rows during resizes at approximately 16 ms intervals. It then switches workspaces, expands the window and sends another command. A successful run preserves the original session, every marker, both intentional duplicates and the order of the entire sample. No clipboard access is needed.

GPUI waits for 120 ms of quiet before committing a Windows local resize. It drains previously queued grid data and keeps the ConPTY viewport anchored at the top when growing. The ordinary Alacritty reflow would pull lines from scrollback into the next repaint. Width expansion may do this too when soft wraps merge. `qterm-terminal/src/conpty.rs` keeps history separate from the reflow of visible rows. Direct SSH and Unix sessions retain the ordinary resize policy. This does not provide a native acknowledgment of future output from ConPTY.

From the root, `python scripts/package-gpui.py --verify-window` runs the unpacked Windows candidate with both short and wrapped prompts. The cross-platform grid tests can run with `cargo test --manifest-path crates/Cargo.toml -p qterm-terminal conpty`.
