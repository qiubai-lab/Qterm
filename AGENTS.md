# Repository Guidelines

## Desktop Direction

**GPUI is the desktop client.** Implement desktop features, UI fixes, and regression tests in `desktop-gpui/`. Preserve compatibility with existing profiles and use disposable copies for migration tests.

## Project Structure & Module Organization

- `desktop-gpui/app/src/` owns the native UI. Start with `main.rs` and `platform/` for window behavior, `chrome.rs` for the title bar, `workspace/` for layouts and tabs, and `terminal/` for terminal rendering and input.
- `desktop-gpui/runtime/src/` manages sessions, transport, files, Git, accounts, and configuration. `desktop-gpui/clipboard/` and `desktop-gpui/xim/` contain platform adapters.
- `crates/` is a separate Cargo workspace. In `qterm-core/`, keep business rules in `domain/`, use cases in `application/`, interfaces in `ports/`, and SSH and persistence adapters in `infrastructure/`. The other crates provide the terminal engine, shared protocol, API client, and server.
- `site/` contains the website. `src/` contains site styles and the simulated React/TypeScript workspace. Keep the demo browser-only and use in-memory services.

## Build, Test, and Development Commands

From the repository root, run `mise run dev` to start Qterm Dev or `mise run dev -- --smoke` for a temporary window smoke test. The `dev-gpui` alias still works. Development builds use `~/.qterm-gpui-dev` by default. Release builds and packaged previews use `~/.qterm-gpui`. See [Development](docs/DEVELOPMENT.md) and the [GPUI README](desktop-gpui/README.md) for setup and platform requirements.

With Make and a POSIX shell, use `make dev`, `make build`, `make check-gpui`, and `make package ARGS=--verify-window`. Use `make check` for both Rust workspaces and the website. Install frontend dependencies first for the combined check. Run `pnpm dev:demo` for the browser demo.

Run direct Cargo commands **from `desktop-gpui/`**, including in Windows PowerShell. This lets rustup select the desktop toolchain pinned in `desktop-gpui/rust-toolchain.toml`. The root and `crates/` use a different Rust version. Native builds and tests require no Node.js dependencies.

| Task | Command |
| --- | --- |
| Run the desktop client | `cargo run --locked -p qterm-desktop` |
| Build the desktop executable | `cargo build --locked -p qterm-desktop` |
| Run a window smoke test with a temporary profile | `cargo run --locked -p qterm-desktop -- --smoke` |
| Run desktop UI unit tests | `cargo test --locked -p qterm-desktop --bin qterm-desktop` |
| Check formatting | `cargo fmt --all -- --check` |
| Lint the desktop workspace | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` |
| Test the desktop workspace | `cargo test --locked --workspace --all-targets --all-features` |

For packaging, run `python scripts/package-gpui.py --verify-window` from the repository root. Add `--msi` on Windows for an installer with WiX 3. The [GPUI workflow](.github/workflows/build-desktop.yml) builds for Apple Silicon and Windows x64. Manual runs only upload artifacts. Matching `v*` tag pushes publish a release.

## Coding Style & Naming Conventions

Follow `.editorconfig` with UTF-8, LF endings, a final newline, and two-space indentation except for four spaces in Rust. Use `rustfmt`, `PascalCase` for Rust types, and `snake_case` for modules and functions. Keep GPUI rendering and interaction in the app, runtime orchestration in the runtime crate, and reusable business rules in the shared crates.

For React and TypeScript, follow the existing ESLint and Hooks rules. Use `PascalCase` for components and types and `camelCase` for functions and variables.

## Testing Guidelines

Keep Rust unit tests beside their modules and integration tests in the relevant crate's `tests/` directory. Cover observable behavior, failure paths, and edge cases. Add regression coverage for authentication, host-key handling, persistence, layouts, and transfers. Document how to run environment-dependent `#[ignore]` tests.

Run focused checks during development. Before integrating GPUI changes, run `make check-gpui` or the formatting, lint, and workspace test commands above. For window and input changes, also run `--smoke` on a graphical desktop. Use `--config-dir <absolute-path>` with a disposable profile for manual testing. Never let multiple versions write to the same profile concurrently.

For shared Rust changes, also run `make check-server` from the root or the equivalent Cargo checks from `crates/`. Routine code and documentation edits do not require a desktop package build.

For React changes, use `pnpm install --frozen-lockfile` and `pnpm check` from the root. Keep Vitest tests alongside the code as `*.test.ts` or `*.test.tsx`. Shared jsdom and Testing Library setup lives in `src/test/`.

## Commit & Pull Request Guidelines

History follows Conventional Commits, primarily `feat: ...`; use imperative subjects such as `fix: reject changed host keys`. Keep commits focused and commit dependency lockfiles. Pull requests should explain behavior, security or migration impact, linked issues/specs, and verification. Include screenshots or recordings for UI changes.
