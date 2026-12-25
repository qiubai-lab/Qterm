#!/usr/bin/env python3
"""Compile a fixed historical reader in a temporary archive. No checkout or profile changes."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BASE = "f4a755e56b7e50e8dbf1757a61d1514a2dc513d5"


def main():
    with tempfile.TemporaryDirectory(prefix="qterm-legacy-") as directory:
        scratch = Path(directory)
        archive = scratch / "baseline.zip"
        subprocess.run(["git", "archive", "--format=zip", "-o", archive, BASE, "crates"],
                       cwd=ROOT, check=True)
        with zipfile.ZipFile(archive) as source:
            for member in source.namelist():
                if not (scratch / member).resolve().is_relative_to(scratch.resolve()):
                    raise ValueError("invalid archive member")
            source.extractall(scratch)
        example = scratch / "crates/qterm-core/examples/legacy_workspace.rs"
        example.parent.mkdir(exist_ok=True)
        shutil.copyfile(ROOT / "scripts/fixtures/legacy-workspace.rs", example)
        target = ROOT / "crates/target"
        subprocess.run(["cargo", "build", "--manifest-path", scratch / "crates/Cargo.toml",
                        "--target-dir", target, "--locked", "-p", "qterm-core",
                        "--example", "legacy_workspace"], cwd=ROOT, check=True)
        reader = target / "debug/examples/legacy_workspace"
        if os.name == "nt":
            reader = reader.with_suffix(".exe")
        subprocess.run(["cargo", "test", "--locked", "-p", "qterm-desktop",
                        "--bin", "qterm-desktop", "legacy_roundtrip", "--",
                        "--ignored", "--nocapture"], cwd=ROOT / "desktop-gpui",
                       env=dict(os.environ, QTERM_LEGACY_READER=str(reader)), check=True)


if __name__ == "__main__":
    main()
