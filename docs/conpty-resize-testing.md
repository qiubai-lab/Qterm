# Windows ConPTY resize regression

Run on Windows from `desktop-gpui`, using the pinned desktop toolchain and a visible desktop.

```powershell
$env:QTERM_SMOKE_SCENE = "resize"
cargo run --locked -p qterm-desktop -- --smoke
Remove-Item Env:QTERM_SMOKE_SCENE
```

The probe dispatches commands in a temporary real window, captures the buffer through the native selection API and checks every sequence number. It writes 40 long lines, two identical rows, and 32 live rows during resizes at approximately 16 ms intervals. It then switches workspaces, expands the window and sends another command. A successful run preserves the original session, every marker, both intentional duplicates and the order of the entire sample. No clipboard access is needed.

GPUI waits for 120 ms of quiet before committing a Windows local resize. It drains previously queued grid data and keeps the ConPTY viewport anchored at the top when growing. The ordinary Alacritty reflow would pull lines from scrollback into the next repaint. Width expansion may do this too when soft wraps merge. `crates/qterm-terminal/src/conpty.rs` keeps history separate from the reflow of visible rows. Direct SSH and Unix sessions retain the ordinary resize policy. This does not provide a native acknowledgment of future output from ConPTY.

From the root, `python scripts/package-gpui.py --verify-window` runs the unpacked Windows candidate with both short and wrapped prompts. The cross-platform grid tests can run with `cargo test --manifest-path crates/Cargo.toml -p qterm-terminal conpty`.
