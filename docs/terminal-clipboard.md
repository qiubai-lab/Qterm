# Terminal clipboard

Qterm supports application-initiated clipboard writes through OSC 52 in both
local and SSH terminals. No shell hook is needed. Applications such as Codex
emit the sequence when copying their own selection; Qterm writes its decoded
text through the existing native clipboard service.

- Supported form: `ESC ] 52 ; c ; BASE64 BEL` (or an `ESC \` terminator).
- An empty selection field also targets the system clipboard.
- Payloads must be canonical Base64 containing valid UTF-8, up to 1 MiB decoded.
  An empty payload clears the clipboard.
- Clipboard queries (`?`), PRIMARY/selection and cut-buffer targets, malformed
  payloads, and oversized writes are ignored. Qterm never returns clipboard
  contents to the application through this protocol.
- Clipboard delivery is limited to the current environment. A replay of saved output does not issue another write.

Use Ctrl+C on Windows/Linux or Command+C on macOS to copy a native terminal
selection. Without a selection, Ctrl+C reaches the shell. A selection painted
by a terminal application may require that application's own copy command.

## Manual verification

In a local POSIX shell or the same SSH session running Codex, run:

```sh
printf '\033]52;c;%s\a' "$(printf %s 'qterm-osc52-test' | base64 | tr -d '\n')"
```

Paste into another application and verify `qterm-osc52-test`. This replaces the
current clipboard. Then select output inside Codex and invoke its copy action
(Ctrl+C or Enter as indicated by its selection footer); verify the copied text
outside Qterm. Also check native selection copy and ordinary
shell Ctrl+C/paste. If a multiplexer is used, verify its OSC 52 passthrough
configuration separately.

Run `make check-server` for the shared terminal engine's parsing, size limits,
and replay tests. Run `make check-gpui` for native clipboard routing tests.
The xterm.js tests cover the browser demo. Verify actual clipboard delivery
on each desktop platform.
