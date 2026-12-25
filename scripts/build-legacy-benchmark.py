#!/usr/bin/env python3
"""Build an instrumented Windows Tauri baseline, outside the working sources.

Requires the pinned historical Git commit and the installed frontend dependencies.
Only for local comparisons with gpui-benchmark.py. Never package this executable.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BASE = "f4a755e56b7e50e8dbf1757a61d1514a2dc513d5"
TARGET = ROOT / "desktop-gpui/target/legacy"
SOURCES = [
    "crates", "src-tauri", "src", "public", "index.html", "package.json", "vite.config.ts",
    "tsconfig.json", "tsconfig.node.json", "README.md", "LICENSE",
]
# Synthetic metrics only. The benchmark has its own app ID, profile, working
# directory and WebView data directory. No desktop window state or update checks.
COMMAND = r'''
#[tauri::command]
fn qterm_bench(app: tauri::AppHandle, data: serde_json::Value) -> String {
    if data["event"] == "fixture" {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).expect("Test fixture required");
        return line;
    }
    if data["event"] == "finish" {
        app.exit(0);
    } else if !data.is_null() {
        println!("QTERM_METRIC {data}");
        if data["event"] == "failed" {
            app.exit(1);
        }
    }
    std::env::var("QTERM_SMOKE_SCENE").unwrap_or_default()
}
'''


def instrument(root):
    config = root / "src-tauri/tauri.conf.json"
    obj = json.loads(config.read_text(encoding="utf-8"))
    obj.update(identifier="dev.qterm.gpui.benchmark", productName="Qterm Legacy Probe")
    obj["app"]["windows"][0].update(width=1120, height=720)
    config.write_text(json.dumps(obj), encoding="utf-8")

    lib = root / "src-tauri/src/lib.rs"
    source = lib.read_text(encoding="utf-8")
    source = source[:source.index("    #[cfg(desktop)]\n    let builder = builder.plugin(\n"
                                  "        tauri_plugin_window_state::")]
    original = lib.read_text(encoding="utf-8")
    source += original[original.index("    builder\n        .on_webview_event"):] + COMMAND
    lib.write_text(source, encoding="utf-8")
    edits = [
        ("src-tauri/src/lib.rs", "let home = app.path().home_dir()?;",
         'let home = std::path::PathBuf::from(std::env::var_os("QTERM_BENCH_TEMP")'
         '.expect("Fixture directory required"));'),
        ("src-tauri/src/lib.rs", "tauri::generate_handler![", "tauri::generate_handler![qterm_bench,"),
        ("src/workspace/WorkspaceShell.tsx", "await checkForUpdateOnStartupOnce()", "null"),
        ("src/workspace/WorkspaceShell.tsx", "const localTerminalLock =",
         "globalThis.__legacy = { hydrated, activeWorkspace, dispatch };\n"
         "  globalThis.__probeWorkspace = useWorkspace();\n  const localTerminalLock ="),
        ("src/workspace/WorkspaceShell.tsx", "const terminalLock = terminalLockState",
         "globalThis.__probeLock = localTerminalLock.lock;\n  const terminalLock = terminalLockState"),
        ("src/terminal/terminalView.ts", "terminalViews.set(sessionKey, view);",
         "terminalViews.set(sessionKey, view);\n  globalThis.__live = terminalViews;\n"
         "  terminal.onRender(() => globalThis.__mark?.());"),
    ]
    for path, old, new in edits:
        file = root / path
        source = file.read_text(encoding="utf-8")
        if source.count(old) != 1:
            raise RuntimeError(f"unexpected historical source at {path}")
        file.write_text(source.replace(old, new), encoding="utf-8")
    with (root / "src/main.tsx").open("a", encoding="utf-8") as main:
        main.write('\nimport "./benchmark";\n')
    for name in ("legacy-benchmark", "legacy-remote", "legacy-gallery"):
        path = "benchmark" if name == "legacy-benchmark" else name
        shutil.copyfile(ROOT / f"scripts/fixtures/{name}.ts", root / f"src/{path}.ts")


def main():
    if os.name != "nt":
        raise SystemExit("The historical fixture currently requires Windows and cmd.exe.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", type=Path, default=TARGET)
    target = parser.parse_args().target.resolve()
    target.mkdir(parents=True, exist_ok=True)
    # Keep the archive under the repository so Vite resolves root node_modules.
    with tempfile.TemporaryDirectory(dir=ROOT, suffix=".local") as dirname:
        root = Path(dirname)
        archive = root / "baseline.zip"
        subprocess.run(["git", "archive", "--format=zip", "-o", archive, BASE, *SOURCES],
                       cwd=ROOT, check=True)
        with zipfile.ZipFile(archive) as source:
            for member in source.namelist():
                if not (root / member).resolve().is_relative_to(root.resolve()):
                    raise ValueError("invalid archive member")
            source.extractall(root)
        instrument(root)
        subprocess.run(["node", ROOT / "node_modules/vite/bin/vite.js", "build"], cwd=root, check=True)
        subprocess.run(["cargo", "build", "--locked", "--release", "--features", "tauri/custom-protocol",
                        "--target-dir", target, "--manifest-path", "src-tauri/Cargo.toml"],
                       cwd=root, check=True)
        probe = target / "qterm-legacy-bench.exe"
        shutil.copyfile(target / "release/Qterm.exe", probe)
        print(probe)


if __name__ == "__main__":
    main()
