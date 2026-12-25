<div align="center">
  <img src="src-tauri/icons/icon.png" width="128" height="128" alt="Qterm icon">
  <h1>Qterm</h1>
  <p>An open-source SSH workspace for remote AI development</p>
  <p><a href="README.md">简体中文</a> · English</p>
  <p>
    <a href="https://github.com/qiubai-lab/Qterm/releases/latest"><img src="https://img.shields.io/github/v/release/qiubai-lab/Qterm?logo=github" alt="Latest release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/qiubai-lab/Qterm" alt="License"></a>
    <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey" alt="macOS, Windows and Linux">
  </p>
  <p><a href="https://qiubai-lab.github.io/Qterm/en/">Website</a> · <a href="https://qiubai-lab.github.io/Qterm/demo/">Live demo</a> · <a href="https://qiubai-lab.github.io/Qterm/en/download/">Install</a></p>
</div>

## Workspace preview

![Qterm workspace with terminal, file, Git and network panels](site/public/screenshots/workspace.png)

Bring local terminals, SSH sessions, files, Git and port forwarding together in persistent workspaces you can freely split.

## Quick start

Explore workspaces and split panes in the [live demo](https://qiubai-lab.github.io/Qterm/demo/), with no installation required. When you are ready to connect your own server, follow the [installation guide](https://qiubai-lab.github.io/Qterm/en/download/).

- **Connect and run:** [Use Claude Code / Codex over SSH](https://qiubai-lab.github.io/Qterm/en/guides/remote-ai/)
- **Provide context:** [Send images and files to a remote agent](https://qiubai-lab.github.io/Qterm/en/guides/remote-agent-files/)
- **Review results:** [Review remote Git changes (Chinese)](https://qiubai-lab.github.io/Qterm/guides/remote-git/)

The demo uses fictional data; it does not connect to servers, run real shell commands or establish tunnels. Run `pnpm dev:demo` to try it locally. See [demo scope and publishing](docs/browser-demo.md) (Chinese).

The current application and browser demo interface are in Chinese. The English website and guides explain how to use the workspace.

## Remote AI development

Run Claude Code, Codex or another CLI agent on your SSH server. Qterm does **not** bundle a model or agent; install and authenticate your chosen CLI separately.

- **Send local context:** paste a screenshot, file or folder into a remote terminal. Qterm uploads it through the SSH session and inserts the remote path without executing a command.
- **Inspect files alongside the agent:** browse, upload, download, preview and edit through SFTP.
- **Follow the terminal directory:** when OSC 7 directory reporting is enabled, open Files or Git at the reported location. You can also choose the path manually.
- **Review remote changes:** inspect diffs, selectively stage files, commit and manage branches, synchronization and conflicts in the selected local or remote repository.
- **Organize projects:** split Terminal, Files, Git and Network Blocks and switch workspaces while active sessions stay in place. This does not promise recovery after disconnection or application exit.

## Install

See the [installation guide](https://qiubai-lab.github.io/Qterm/en/download/) or download from [GitHub Releases](https://github.com/qiubai-lab/Qterm/releases/latest).

### macOS

The project-maintained Homebrew tap supports Apple Silicon and Intel:

```sh
brew tap qiubai-lab/tap
# One-time trust step for Homebrew 6.0+; skip on older versions.
brew trust qiubai-lab/tap
brew install --cask qterm
```

The app is not currently notarized by Apple. The cask removes Qterm’s quarantine attribute during installation; review the [tap](https://github.com/qiubai-lab/homebrew-tap) before trusting it. For manual DMG installation and first-launch troubleshooting, see the [Chinese README](README.md#macos).

Update with:

```sh
brew update
brew upgrade --cask qterm
```

### Windows and Linux

Choose an x64 `.msi` or NSIS `.exe` installer for Windows. On Linux, use `.deb`, `.rpm`, or an `.AppImage` with executable permission. New versions are published as release assets.

### Native desktop candidate

Run `cargo run --locked -p qterm-desktop` from [desktop-gpui](desktop-gpui/README.md). The GPUI candidate uses its own Rust toolchain and configuration directory (`~/.qterm-gpui`). It connects to local shells, SSH hosts and Qterm Server without a WebView. Legacy browser panels appear as removable placeholders. Test migration on a copy. The existing desktop release channel remains available while platform validation continues. See the [verification record](docs/qb-spec/evidence/QB-20261224-gpui-terminal/README.md) for platform coverage, screenshots and upgrade tests.

### Self-hosted API server

Qterm Server provides a single-user API over HTTP and WebSocket. Enter the configured `QTERM_PUBLIC_ORIGIN` in the desktop client. The root path returns 404. Use `/healthz` to check readiness. The Linux AMD64 image uses host networking and runs as root by default. Configure HTTPS for public access. See the [container deployment guide](docs/container-deployment.md) for setup, persistence, upgrades and backups.

## Connections and security

Qterm supports one-time passwords, saved encrypted credentials, private keys and SSH Agent. First connections require host-key fingerprint confirmation; changed trusted keys are blocked by default. The credential vault uses Argon2id-derived keys and AES-256-GCM encryption, with an offline recovery key.

OSC 7 integration installs temporary session hooks without editing shell startup files, but those commands can appear in shell history. Disable directory tracking in advanced settings if you do not want the hooks. See the [security model](docs/security-model.md) and [troubleshooting](docs/troubleshooting.md) for limitations (Chinese).

## Development and contributions

Qterm is built with Tauri 2, React, TypeScript and Rust.

Use the pinned toolchain and platform prerequisites in the [development guide](docs/DEVELOPMENT.md):

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` starts only the browser frontend and does not provide native SSH/SFTP IPC. `pnpm dev:demo` starts the simulated demo. Run `pnpm check` for frontend verification; see [AGENTS.md](AGENTS.md) for backend checks and contribution conventions.

Issues, documentation improvements and pull requests are welcome. Include regression coverage for authentication, host keys, persistence, layouts and transfers. Attach screenshots or recordings for UI changes.

## License

Qterm is licensed under [GNU GPL version 3 only](LICENSE), SPDX identifier `GPL-3.0-only`. Consult the license for modification and redistribution requirements.
