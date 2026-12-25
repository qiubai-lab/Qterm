#!/usr/bin/env python3
"""Exercise a trusted, unpacked Qterm preview under a private Applications directory."""
import argparse
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

APP_NAME = "Qterm GPUI.app"
APP_ID = "dev.qterm.gpui"
BINARY = Path("Contents/MacOS/qterm-desktop")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def inspect(bundle):
    require(not bundle.is_symlink() and bundle.is_dir(), f"Refusing a symlink or non-app at {bundle}")
    require(all(not item.is_symlink() for item in bundle.rglob("*")), "unexpected bundle symlink")
    info = plistlib.loads((bundle / "Contents/Info.plist").read_bytes())
    require(isinstance(info, dict) and info.get("CFBundleIdentifier") == APP_ID,
            f"Refusing a different app identity at {bundle}")
    version = info["CFBundleShortVersionString"]
    require(info["CFBundleExecutable"] == BINARY.name, "unexpected executable")
    require(isinstance(version, str) and info["CFBundleVersion"] == version
            and re.fullmatch(r"\d+\.\d+\.\d+", version),
            "inconsistent version")
    require(info["CFBundlePackageType"] == "APPL" and info["NSHighResolutionCapable"],
            "expected a high-resolution application")
    require(info["CFBundleIconFile"] == "Qterm.icns"
            and (bundle / "Contents/Resources/Qterm.icns").is_file(), "missing app icon")
    if "CFBundleIconName" in info:
        catalog = bundle / "Contents/Resources/Assets.car"
        require(info["CFBundleIconName"] == "Qterm" and catalog.is_file() and catalog.stat().st_size,
                "missing or invalid macOS icon catalog")
    require((bundle / BINARY).is_file(), "missing app binary")
    return version


def native_check(app, env, verify_window):
    binary = app / BINARY
    version = inspect(app)
    require(os.access(binary, os.X_OK), "executable flag was lost")
    arch = platform.machine()
    require(arch in {"arm64", "x86_64"}, "unsupported host architecture")
    # lipo treats every argument following -verify_arch as an architecture.
    subprocess.run(["lipo", binary, "-verify_arch", arch], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    linked = subprocess.check_output(["otool", "-L", binary], text=True).lower()
    require(not any(name in linked for name in ("webkit.framework", "libnode.", "electron.framework")),
            "unexpected browser dependency")
    actual = subprocess.check_output([binary, "--version"], env=env, text=True, timeout=15)
    require(actual.strip() == f"Qterm GPUI {version}", "app version differs from plist")
    if verify_window:
        subprocess.run([binary, "--smoke"], env=dict(env, QTERM_SMOKE_SCENE="closing"),
                       cwd=env["HOME"], check=True, timeout=90)
    print(f"Verified Qterm GPUI {version} ({arch})", flush=True)


def move_copy(source, destination):
    # The portable fixture can meet a short-lived sharing lock on Windows.
    # Never replace an existing destination or retry an actual macOS error.
    for attempt in range(6):
        require(not os.path.lexists(destination), f"Destination already exists: {destination}")
        try:
            source.rename(destination)
            return
        except PermissionError as error:
            if getattr(error, "winerror", None) not in (5, 32) or attempt == 5:
                raise
            time.sleep(.025 * (attempt + 1))


def rehearse(root, current, previous, verify):
    home = root / "private home"
    apps = home / "Applications"
    apps.mkdir(parents=True)
    installed = apps / APP_NAME
    backup = root / "retained.app"
    staged = root / "update.app"
    profile = home / ".qterm-gpui/device"
    profile.mkdir(parents=True)
    marker = profile / "owned-by-user"
    marker.write_bytes(b"preserve")
    env = dict(os.environ, HOME=str(home), ZDOTDIR=str(home), TMPDIR=str(root),
               SHELL="/bin/zsh", HISTFILE="/dev/null")

    def check_install():
        verify(installed, env)
        require(marker.read_bytes() == b"preserve", "replaced the profile")

    inspect(previous)
    inspect(current)
    shutil.copytree(previous, installed, symlinks=True)
    check_install()
    shutil.copytree(current, staged, symlinks=True)
    move_copy(installed, backup)
    try:
        move_copy(staged, installed)
        check_install()
    finally:
        # Move only our private copies. No operation ever targets /Applications.
        if installed.exists():
            move_copy(installed, root / "removed.app")
        move_copy(backup, installed)
        check_install()
    move_copy(installed, root / "uninstalled.app")
    require(not installed.exists() and marker.read_bytes() == b"preserve",
            "unexpected removal result")


def exercise(current, previous=None, verify_window=False):
    if sys.platform != "darwin":
        raise RuntimeError("native verification requires macOS")
    with tempfile.TemporaryDirectory(prefix="qterm-mac-") as tmp:
        rehearse(Path(tmp), current, previous or current,
                 lambda app, env: native_check(app, env, verify_window))
    print("PASS: private macOS installation, replacement, rollback and removal", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--verify-window", action="store_true")
    args = parser.parse_args()
    exercise(args.app, args.previous, args.verify_window)
