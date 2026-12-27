#!/usr/bin/env python3
"""Build and install Qterm GPUI on macOS or Windows x64 without changing profiles."""
import argparse
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

import gpui_windows_installer as windows
from gpui_macos_installer import APP_NAME, BINARY, inspect, move_copy, native_check, require


def build_package(root, pattern, verify_window, *options):
    # Never pick a stale candidate from target/ or a previous installation.
    command = [sys.executable, Path(__file__).with_name("package-gpui.py"), "--output", root, *options]
    if verify_window:
        command.append("--verify-window")
    subprocess.run(command, check=True)
    packages = list(root.glob(pattern))
    require(len(packages) == 1 and packages[0].is_file() and not packages[0].is_symlink(),
            f"Expected exactly one package matching {pattern}")
    return packages[0]


def install_windows(wix_bin, dry_run, verify_window):
    folder = windows.install_folder()
    windows.check_destination(folder)
    print(f"Build and verify the Windows x64 release, then install or update {folder} "
          "for the current user.", flush=True)
    wix = windows.toolset(wix_bin)
    print(f"WiX 3 tools: {wix}", flush=True)
    if dry_run:
        return

    with tempfile.TemporaryDirectory(prefix="qterm-build-") as tmp:
        msi = build_package(Path(tmp), "Qterm-GPUI-*-windows-x64.msi", verify_window,
                            "--msi", "--wix-bin", wix)
        windows.install_msi(msi, folder)


def require_closed(app):
    binary = app / BINARY
    message = f"Quit {app} before running mise run install-local."
    # A newly launched process can be visible before lsof lists its mappings.
    commands = subprocess.check_output(["/bin/ps", "-axww", "-o", "comm="],
                                       text=True, errors="replace", timeout=15).splitlines()
    require(str(binary) not in commands and str(binary.resolve()) not in commands, message)
    # Also match by inode for relative paths and aliases. Ignore ordinary readers.
    result = subprocess.run(["/usr/sbin/lsof", "-a", "-d", "txt", "-t", "--", binary],
                            capture_output=True, text=True, timeout=15)
    require(not result.stdout.strip(), message)
    require(result.returncode in (0, 1) and not result.stderr.strip(),
            f"Could not check whether Qterm GPUI is running: {result.stderr.strip()}")


def check_destination(app):
    """Check before building and again just before replacing the destination."""
    previous = app.with_suffix(".app.previous")
    require(not os.path.lexists(previous), f"Check the previous installation at {previous} first.")
    if not os.path.lexists(app):
        return None

    inspect(app)
    require_closed(app)
    return previous


def replace_app(staged, app, verify):
    verify(staged)
    previous = check_destination(app)
    if previous:
        # Keep the backup outside temporary storage so it survives a failed rollback.
        move_copy(app, previous)
    installed = False
    try:
        move_copy(staged, app)
        installed = True
        verify(app)
    except BaseException:
        try:
            if installed:
                move_copy(app, staged)
            if previous:
                move_copy(previous, app)
        except (OSError, ValueError) as error:
            recovery = f" Previous app retained at {previous}." if previous else ""
            raise RuntimeError(f"Could not roll back {app}.{recovery}") from error
        raise
    if previous:
        shutil.rmtree(previous)


def install_macos(apps, dry_run, verify_window):
    apps = apps.expanduser()
    require(apps.is_absolute(), "--applications-dir must be an absolute directory")
    require(not os.path.lexists(apps) or apps.is_dir(), f"Expected a directory at {apps}")
    if apps.exists():
        require(os.access(apps, os.W_OK | os.X_OK),
                f"Cannot write to {apps}. Use --applications-dir ~/Applications instead.")
    app = apps / APP_NAME
    previous = check_destination(app)
    print(f"Build, sign and verify Qterm GPUI in release mode, then install {app}", flush=True)
    if previous:
        print(f"Keep the previous version at {previous} until verification succeeds.", flush=True)
    if dry_run:
        return

    with tempfile.TemporaryDirectory(prefix="qterm-build-") as tmp:
        archive = build_package(Path(tmp), "Qterm-GPUI-*-macos-*.zip", verify_window)
        apps.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".qterm-install-", dir=apps) as stage:
            subprocess.run(["/usr/bin/ditto", "-x", "-k", archive, stage], check=True)
            staged = Path(stage) / archive.stem / APP_NAME
            env = dict(os.environ, HOME=tmp, CFFIXED_USER_HOME=tmp)
            replace_app(staged, app, lambda path: native_check(path, env, verify_window=False))
    print(f'Installed {app}\nLaunch with: open "{app}"')


def install(apps, dry_run, verify_window, wix_bin=None):
    if sys.platform == "darwin":
        require(wix_bin is None, "--wix-bin is only available on Windows")
        install_macos(apps or Path("/Applications"), dry_run, verify_window)
    elif sys.platform == "win32":
        require(apps is None, "--applications-dir is only available on macOS")
        install_windows(wix_bin, dry_run, verify_window)
    else:
        raise ValueError("Local installation supports macOS and Windows x64")


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--applications-dir", type=Path,
                        help="macOS: absolute installation directory (default: /Applications)")
    parser.add_argument("--wix-bin", type=Path, help="Windows: WiX 3 directory containing candle.exe")
    parser.add_argument("--dry-run", action="store_true", help="check the destination without building or installing")
    parser.add_argument("--verify-window", action="store_true", help="run window smoke tests before installing")
    args = parser.parse_args()
    try:
        install(args.applications_dir, args.dry_run, args.verify_window, args.wix_bin)
    except (OSError, ValueError, RuntimeError, KeyError, plistlib.InvalidFileException,
            subprocess.SubprocessError) as error:
        parser.exit(1, f"install-local: {error}\n")


if __name__ == "__main__":
    main()
