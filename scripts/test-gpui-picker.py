#!/usr/bin/env python3
"""Exercise the native save dialog without selecting a destination.

Windows uses psutil to address the child process's own modal window. Linux
starts a new X server and D-Bus session before invoking the desktop portal.
"""
import argparse
import ctypes as ct
from ctypes import wintypes as win
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]


def cancel(child):
    import psutil

    user = ct.WinDLL("user32", use_last_error=True)
    callback = ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
    user.EnumThreadWindows.argtypes = (win.DWORD, callback, win.LPARAM)
    user.GetClassNameW.argtypes = (win.HWND, win.LPWSTR, ct.c_int)
    user.GetWindowThreadProcessId.argtypes = (win.HWND, ct.POINTER(win.DWORD))
    user.IsWindowVisible.argtypes = (win.HWND,)
    user.PostMessageW.argtypes = (win.HWND, win.UINT, win.WPARAM, win.LPARAM)
    process = psutil.Process(child.pid)
    sent = False

    @callback
    def check(hwnd, _):
        nonlocal sent
        pid = win.DWORD()
        user.GetWindowThreadProcessId(hwnd, ct.byref(pid))
        if pid.value != child.pid or sent or not user.IsWindowVisible(hwnd):
            return True
        name = ct.create_unicode_buffer(80)
        if user.GetClassNameW(hwnd, name, 80) and name.value == "#32770":
            if child.poll() is None:
                sent = bool(user.PostMessageW(hwnd, 0x0010, 0, 0))  # WM_CLOSE
        return not sent

    start = time.monotonic()
    while not sent and child.poll() is None and time.monotonic() - start < 45:
        for thread in process.threads():
            user.EnumThreadWindows(thread.id, check, 0)
            if sent:
                break
        time.sleep(.1)
    if not sent or child.wait(timeout=50) != 0:
        raise RuntimeError("Native picker or draft restoration failed")


def portal(exe):
    if "xvfb-run." not in os.environ.get("XAUTHORITY", "") or not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
        raise RuntimeError("a private X server and bus are required")
    with subprocess.Popen([exe, "--smoke"]) as child:
        try:
            for _ in range(260):
                if child.poll() is not None:
                    raise RuntimeError("app exited before the native save dialog opened")
                result = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "^Save File$"],
                                        stdout=subprocess.PIPE, timeout=5)
                if result.stdout:
                    window, = result.stdout.split()
                    subprocess.run(["xdotool", "windowfocus", "--sync", window,
                                    "key", "Escape"], check=True, timeout=5)
                    break
                time.sleep(.08)
            else:
                raise RuntimeError("no portal save window")
            if child.wait(timeout=40):
                raise RuntimeError("draft lost after portal cancellation")
        finally:
            if child.poll() is None:
                child.kill()
    print("PASS: XDG portal cancellation, draft, Escape and focus", flush=True)
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS="unix:path=" + os.environ["HOME"] + "/absent",
               QTERM_SMOKE_SCENE="picker-error")
    result = subprocess.run([exe, "--smoke"], env=env, check=True, timeout=50, stderr=subprocess.PIPE)
    if b"Picker dismissal preserves the masked draft" not in result.stderr:
        raise RuntimeError("candidate did not run the missing-portal scenario")
    print("PASS: missing portal restores the draft with a visible error", flush=True)


def linux(exe, tmp, env):
    env.update(HOME=tmp, XDG_CONFIG_HOME=tmp, XDG_CACHE_HOME=tmp, XDG_DATA_HOME=tmp,
               XDG_RUNTIME_DIR=tmp, XDG_CURRENT_DESKTOP="XFCE", XDG_SESSION_TYPE="x11",
               GSETTINGS_BACKEND="memory", GDK_BACKEND="x11", LC_ALL="C.UTF-8")
    for key in ("DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS",
                "XMODIFIERS", "GIO_USE_PORTALS", "GTK_USE_PORTAL"):
        env.pop(key, None)
    worker = "import runpy,sys; runpy.run_path(sys.argv[1])['portal'](sys.argv[2])"
    subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1280x800x24 -nolisten tcp",
                    "dbus-run-session", "--", sys.executable, "-c", worker,
                    str(Path(__file__).resolve()), exe], env=env, cwd=tmp, check=True, timeout=125)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    name = "qterm-desktop.exe" if os.name == "nt" else "qterm-desktop"
    parser.add_argument("--exe", type=Path, default=ROOT / "desktop-gpui/target/debug" / name)
    args = parser.parse_args()
    if os.name != "nt" and sys.platform != "linux":
        parser.error("requires Windows or Linux")
    with tempfile.TemporaryDirectory(prefix="qterm-picker-") as tmp:
        env = dict(os.environ, TMP=tmp, TEMP=tmp, TMPDIR=tmp, QTERM_SMOKE_SCENE="picker")
        exe = args.exe.resolve(strict=True)
        if sys.platform == "linux":
            return linux(exe, tmp, env)
        with subprocess.Popen([exe, "--smoke"], env=env, cwd=tmp) as child:
            try:
                cancel(child)
            finally:
                if child.poll() is None:
                    child.kill()
        print("PASS: Windows save dialog cancellation, recovery draft, Escape and focus")


if __name__ == "__main__":
    main()
