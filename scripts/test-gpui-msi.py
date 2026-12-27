#!/usr/bin/env python3
"""Verify trusted local MSI files in a disposable Wine prefix or fresh Windows runner."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from zipfile import ZipFile

import gpui_windows_installer as windows


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def locations(profile):
    if profile:
        appdata = profile / "AppData"
        local, roaming = appdata / "Local", appdata / "Roaming"
    else:
        local, roaming = Path(os.environ["LOCALAPPDATA"]), Path(os.environ["APPDATA"])
    return (local / "Qterm GPUI Preview",
            roaming / "Microsoft/Windows/Start Menu/Programs/Qterm GPUI Preview.lnk")


def verify(installer, current, previous, package, profile=None):
    folder, link = locations(profile)
    require(not folder.exists() and not link.exists(), "preview already present")
    exe = folder / "qterm-desktop.exe"
    canary = None
    if profile:
        canary = profile / ".qterm-gpui/device/workspaces.json"
        canary.parent.mkdir(parents=True)
        canary.write_bytes(b'{"schemaVersion":10}')
    active = None
    try:
        if previous:
            installer("/i", previous)
            active = previous
            require(exe.is_file() and link.is_file(), "previous preview not installed")
            earlier = exe.read_bytes()
        installer("/i", current)
        active = current
        require(link.is_file(), "missing Start menu shortcut")
        if profile is None:
            require(windows.registered_folder() == folder, "local installer cannot identify this upgrade target")
        files = ("LICENSE", "README.md", "dependencies.json", "qterm-desktop.exe")
        with ZipFile(package) as archive:
            for name in files:
                require((folder / name).read_bytes() == archive.read(f"{package.stem}/{name}"),
                        f"installed file differs from the verified archive: {name}")
        print("PASS: installed program, license, documentation, dependencies and shortcut", flush=True)
        if previous:
            require(earlier != exe.read_bytes(), "use a distinct earlier executable")
            installer("/i", previous, blocked=True)
            with ZipFile(package) as archive:
                require(exe.read_bytes() == archive.read(f"{package.stem}/{exe.name}"),
                        "a blocked downgrade replaced the executable")
            print("PASS: upgraded preview and rejected in-place downgrade", flush=True)
        installer("/x", current)
        active = None
        require(not folder.exists() and not link.exists(), "uninstall left preview files")
        if previous:
            installer("/i", previous)
            active = previous
            require(exe.read_bytes() == earlier, "restored package did not match")
        else:
            installer("/i", current)
            active = current
        extra = folder / "user-created-test.txt"
        with extra.open("xb") as fp:
            fp.write(b"fixture")
        installer("/x", active)
        active = None
        require(not exe.exists() and not link.exists() and extra.read_bytes() == b"fixture",
                "uninstall mishandled user files or shortcut")
        if canary:
            require(canary.read_bytes() == b'{"schemaVersion":10}', "user data was overwritten")
        extra.unlink()
        folder.rmdir()
        print("PASS: uninstall, reinstall, unrelated files and cleanup", flush=True)
    finally:
        if active:
            installer("/x", active)


def wine_test(launcher, current, previous, package):
    with tempfile.TemporaryDirectory(prefix="qterm-msi-") as directory:
        root = Path(directory)
        prefix = root / "prefix"
        env = dict(os.environ, HOME=directory, WINEARCH="win64", WINEPREFIX=str(prefix),
                   WINEDEBUG="-all", XDG_CONFIG_HOME=directory, XDG_DATA_HOME=directory)

        def run(*args):
            return subprocess.run([launcher, *args], cwd=root, env=env, timeout=125).returncode

        def installer(action, filename, blocked=False):
            local = prefix / "drive_c" / filename.name
            shutil.copyfile(filename, local)
            code = run("msiexec", action, "C:\\" + filename.name, "/qn", "/norestart")
            require((code > 0) if blocked else (code == 0), f"msiexec {action} returned {code}")

        require(run("wineboot", "-i") == 0, "Wine failed to initialize")
        try:
            users = prefix / "drive_c/users"
            profile, = [p for p in users.iterdir() if p.is_dir() and p.name.lower() != "public"]
            verify(installer, current, previous, package, profile)
        finally:
            run("wineboot", "-s")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("msi", type=Path)
    parser.add_argument("--previous", type=Path, help="older GPUI MSI with a lower product version")
    target = parser.add_mutually_exclusive_group(required=True)
    target.add_argument("--wine", type=Path, help="path to the x64 Wine loader on Linux")
    target.add_argument("--native", action="store_true",
                        help="install and uninstall for the current user on a fresh Windows runner")
    args = parser.parse_args()
    current = args.msi.resolve(strict=True)
    previous = args.previous.resolve(strict=True) if args.previous else None
    package = current.with_suffix(".zip").resolve(strict=True)
    if args.wine:
        if os.name == "nt":
            parser.error("--wine requires Linux")
        wine_test(args.wine.resolve(strict=True), current, previous, package)
        return
    if os.name != "nt":
        parser.error("--native requires Windows")

    def installer(action, filename, blocked=False):
        if action == "/i" and filename == current and not blocked:
            windows.install_msi(filename, windows.install_folder(), timeout=180)
            return
        code = subprocess.run(["msiexec.exe", action, filename, "/qn", "/norestart"],
                              timeout=180).returncode
        require((code == 1603) if blocked else (code == 0), f"msiexec {action} returned {code}")

    verify(installer, current, previous, package)


if __name__ == "__main__":
    main()
