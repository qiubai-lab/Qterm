#!/usr/bin/env python3
"""Replay the S1 compatibility matrix against a private historical xterm worker.

Run with the current GPUI Rust toolchain and installed workspace dev dependencies.
On Windows, --tauri also runs the instrumented historical client. The exported
sources and worker live only in a temporary directory. No static site is built.
"""
import argparse
import base64
import hashlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BASE = "f4a755e56b7e50e8dbf1757a61d1514a2dc513d5"
TARGET = ROOT / "desktop-gpui/target/s1-fixture"


def export(root):
    archive = root / "baseline.zip"
    subprocess.run(["git", "archive", "--format=zip", "-o", archive, BASE, "crates",
                    "scripts/build-server-screen.mjs", "src/server/screen", "pnpm-lock.yaml"],
                   cwd=ROOT, check=True)
    with zipfile.ZipFile(archive) as source:
        for member in source.namelist():
            if not (root / member).resolve().is_relative_to(root.resolve()):
                raise ValueError("invalid archive member")
        source.extractall(root)

    # S1 is the old service with exactly the static fallback removed.
    path = root / "crates/qterm-server/src/router.rs"
    before = path.read_text(encoding="utf8")
    fallback = ".fallback_service(ServeDir::new(&state.config.assets).append_index_html_on_directories(true))"
    if before.count(fallback) != 1:
        raise ValueError("unexpected historical router")
    path.write_text(before.replace(fallback, "").replace("services::ServeDir, ", ""), encoding="utf8")


def worker(root):
    # This retired dependency must never be installed into either product.
    # Verify the old lockfile before opening any entry in its npm tarball.
    lock = (root / "pnpm-lock.yaml").read_text(encoding="utf8")
    entry = lock.split("'@xterm/addon-serialize@0.14.0':", 1)[1]
    expected = entry.split("integrity: sha512-", 1)[1].split("}", 1)[0]
    url = "https://registry.npmjs.org/@xterm/addon-serialize/-/addon-serialize-0.14.0.tgz"
    with urllib.request.urlopen(url, timeout=30) as response:
        archive = response.read(4 * 1024 * 1024)
    if base64.b64encode(hashlib.sha512(archive).digest()).decode() != expected:
        raise ValueError("unexpected archive digest")
    directory = root / "node_modules/@xterm/addon-serialize"
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
        for item in tar:
            if not item.isfile() or not item.name.startswith("package/"):
                continue
            out = (directory / item.name[8:]).resolve()
            if not out.is_relative_to(directory.resolve()):
                raise ValueError("invalid npm path")
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_bytes(tar.extractfile(item).read())
    subprocess.run(["node", "scripts/build-server-screen.mjs"], check=True, cwd=root)
    return root / "dist-server/screen.mjs"


def run(root, tauri):
    export(root)
    module = worker(root)
    subprocess.run(["cargo", "build", "--locked", "-p", "qterm-server",
                    "--manifest-path", "crates/Cargo.toml", "--target-dir", TARGET],
                   cwd=root, check=True)
    executable = TARGET / "debug" / ("qterm-server.exe" if os.name == "nt" else "qterm-server")
    env = {k: v for k, v in os.environ.items() if not k.startswith("QTERM_")}
    env.update(QTERM_TEST_BINARY=str(executable), QTERM_SCREEN_WORKER=str(module),
               QTERM_NODE=shutil.which("node"), QTERM_ASSETS_DIR=str(root / "empty"))
    if tauri:
        subprocess.run([sys.executable, "scripts/test-legacy-remote.py", "--exe", tauri],
                       cwd=ROOT, env=env, check=True)
    for workspace, package, suite in [
        ("crates", "qterm-client", "live"),
        ("desktop-gpui", "qterm-runtime", "remote"),
        ("desktop-gpui", "qterm-desktop", "server"),
    ]:
        subprocess.run(["cargo", "test", "--locked", "-p", package, "--test", suite,
                        "--", "--ignored", "--test-threads=1"], cwd=ROOT / workspace,
                       env=env, check=True)
    print("PASS: S1 API-only service with historical VT snapshots")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tauri", type=Path, help="qterm-legacy-bench.exe from build-legacy-benchmark.py")
    args = parser.parse_args()
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET) as temp:
        run(Path(temp), args.tauri.resolve() if args.tauri else None)
