#!/usr/bin/env python3
"""Build and install Qterm GPUI.app on macOS without changing any profiles."""
import argparse
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile

from gpui_macos_installer import APP_NAME, BINARY, inspect, move_copy, native_check, require


def require_closed(app):
    binary = app / BINARY
    message = f"Quit {app} before running make install-local."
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


def install(apps, dry_run, verify_window):
    if sys.platform != "darwin":
        raise ValueError("make install-local requires macOS")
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

    # Only use this build's private archive. Never pick a stale candidate from target/.
    with tempfile.TemporaryDirectory(prefix="qterm-build-") as tmp:
        root = Path(tmp)
        command = [sys.executable, Path(__file__).with_name("package-gpui.py"), "--output", root]
        if verify_window:
            command.append("--verify-window")
        subprocess.run(command, check=True)
        archives = list(root.glob("Qterm-GPUI-*-macos-*.zip"))
        require(len(archives) == 1, "Expected exactly one macOS package")
        archive = archives[0]
        apps.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".qterm-install-", dir=apps) as stage:
            subprocess.run(["/usr/bin/ditto", "-x", "-k", archive, stage], check=True)
            staged = Path(stage) / archive.stem / APP_NAME
            env = dict(os.environ, HOME=tmp, CFFIXED_USER_HOME=tmp)
            replace_app(staged, app, lambda path: native_check(path, env, verify_window=False))
    print(f'Installed {app}\nLaunch with: open "{app}"')


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--applications-dir", type=Path, default=Path("/Applications"),
                        help="absolute installation directory (default: /Applications)")
    parser.add_argument("--dry-run", action="store_true", help="check the destination without building or installing")
    parser.add_argument("--verify-window", action="store_true", help="run window smoke tests before installing")
    args = parser.parse_args()
    try:
        install(args.applications_dir, args.dry_run, args.verify_window)
    except (OSError, ValueError, RuntimeError, KeyError, plistlib.InvalidFileException,
            subprocess.SubprocessError) as error:
        parser.exit(1, f"install-local: {error}\n")


if __name__ == "__main__":
    main()
