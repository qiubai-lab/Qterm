"""Capture paired synthetic Windows workbench states. Requires psutil, Pillow and AsyncSSH.

Only trusted test executables and temporary data. PrintWindow targets a single
fixture-owned HWND and never reads the screen, clipboard or global input.
"""
import argparse
import ctypes as ct
from ctypes import wintypes as win
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time

import psutil
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("portable", ROOT / "scripts/test-gpui-windows.py")
portable = importlib.util.module_from_spec(spec)
spec.loader.exec_module(portable)
THEMES = ("cyberpunk", "dark", "light")
SCENES = ("single", "split", "search", "connecting", "verify", "lock")
EXTRA = {
    "cyberpunk": ["files", "ime", "drag"],
    "dark": ["code", "conflict", "git", "narrow", "tabs"],
    "light": ["dialog", "editor", "image"],
}


class Header(ct.Structure):
    _fields_ = [("size", win.DWORD), ("width", win.LONG), ("height", win.LONG),
                ("planes", win.WORD), ("bits", win.WORD), ("extra", win.DWORD * 6)]


def capture(pid, path):
    user, gdi = ct.windll.user32, ct.windll.gdi32
    user.GetDC.restype = win.HDC
    gdi.SelectObject.restype = win.HANDLE
    gdi.CreateCompatibleDC.restype = win.HDC
    gdi.CreateCompatibleBitmap.restype = win.HANDLE
    hwnd, = portable.windows(pid)
    rect = win.RECT()
    if not user.GetClientRect(hwnd, ct.byref(rect)):
        raise ct.WinError()
    width, height = rect.right, rect.bottom
    if not (500 <= width <= 8192 and 390 <= height <= 8192):
        raise ValueError("unexpected capture dimensions")
    source = win.HDC(user.GetDC(hwnd))
    dest = win.HDC(gdi.CreateCompatibleDC(source))
    bitmap = win.HANDLE(gdi.CreateCompatibleBitmap(source, width, height))
    previous = win.HANDLE(gdi.SelectObject(dest, bitmap))
    try:
        if not user.PrintWindow(hwnd, dest, 3):
            raise ct.WinError()
        gdi.SelectObject(dest, previous)
        header = Header(ct.sizeof(Header), width, -height, 1, 32)
        pixels = ct.create_string_buffer(width * height * 4)
        if not gdi.GetDIBits(dest, bitmap, 0, height, pixels, ct.byref(header), 0):
            raise ct.WinError()
        picture = Image.frombuffer("RGB", (width, height), pixels, "raw", "BGRX", 0, 1)
        if not picture.getbbox():
            raise RuntimeError("empty window capture")
        picture.save(path)
        print(path.name, width, height, flush=True)
    finally:
        gdi.SelectObject(dest, previous)
        gdi.DeleteObject(bitmap)
        gdi.DeleteDC(dest)
        user.ReleaseDC(hwnd, source)


def legacy(work, binary, output, fixture, env):
    if binary.name != "qterm-legacy-bench.exe":
        raise ValueError("requires the instrumented historical executable")
    pending = {(s, t) for s in SCENES for t in THEMES}
    with socket.socket() as stalled:
        stalled.bind(("127.0.0.1", 0))
        stalled.listen()
        env.update(QTERM_SMOKE_SCENE="gallery", QTERM_BENCH_TEMP=str(work), HOME=str(work),
                   USERPROFILE=str(work), WEBVIEW2_USER_DATA_FOLDER=str(work / "webview"))
        with subprocess.Popen([binary, "--smoke"], cwd=work, env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace") as app:
            observed = set()
            process = psutil.Process(app.pid)
            watchdog = threading.Timer(150, app.kill)
            watchdog.start()
            try:
                payload = dict(fixture, stall=stalled.getsockname()[1])
                app.stdin.write(json.dumps(payload) + "\n")
                app.stdin.close()
                for line in app.stdout:
                    if not line.startswith("QTERM_METRIC "):
                        continue
                    event = json.loads(line.removeprefix("QTERM_METRIC "))
                    if event["event"] == "failed":
                        raise RuntimeError(event["description"])
                    if event["event"] == "capture":
                        scene, theme = event["name"], event["theme"]
                        observed.update(process.children(recursive=True))
                        pending.remove((scene, theme))
                        capture(app.pid, output / f"legacy-{scene}-{theme}.png")
                if app.wait() or pending:
                    raise RuntimeError(f"missing historical captures {pending}")
            finally:
                watchdog.cancel()
                if app.poll() is None:
                    app.kill()
                app.wait(timeout=10)
                # Tauri's WebView2 helper processes retain their temporary
                # database handles briefly after the hosting window exits.
                _, living = psutil.wait_procs(list(observed), timeout=10)
                if any(child.is_running() for child in living):
                    raise RuntimeError("legacy child survived the window")


def native(work, binary, output, fixture, env):
    for theme in THEMES:
        scenes = ["single", "split", "search", "lock", "ssh", *EXTRA[theme]]
        if theme in ("dark", "light"):
            scenes.append("contrast")
        for task in scenes:
            contrast = task == "contrast"
            scene = "search" if contrast else task
            command = [binary, "--smoke"]
            if contrast:
                command.append("--high-contrast")
            with tempfile.TemporaryDirectory(dir=work) as temp:
                env.update(QTERM_SMOKE_SCENE=scene, QTERM_SMOKE_THEME=theme,
                           TEMP=temp, TMP=temp, TMPDIR=temp)
                with subprocess.Popen(command, cwd=temp, env=env,
                                      stdin=subprocess.PIPE, text=True) as app:
                    try:
                        if scene == "ssh":
                            app.stdin.write("{port} {fingerprint} {password}\n".format(**fixture))
                        app.stdin.close()
                        names = ("connecting", "rejected", "verify") if scene == "ssh" else [scene]
                        for name in names:
                            marker = "ssh." + name if scene == "ssh" else "smoke.ok"
                            if scene == "drag":
                                marker = "drag.preview"
                            start = time.monotonic()
                            while not any(Path(temp).glob("*/" + marker)):
                                if app.poll() is not None or time.monotonic() - start > 35:
                                    raise RuntimeError("missing native frame " + name)
                                time.sleep(.04)
                            time.sleep(.24)
                            capture(app.pid, output / f"{task if contrast else name}-{theme}.png")
                        if app.wait(timeout=45):
                            raise RuntimeError("native workflow failed")
                    finally:
                        if app.poll() is None:
                            app.kill()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy", type=Path)
    parser.add_argument("--native", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if os.name != "nt" or not (args.native or args.legacy):
        parser.error("requires Windows and --native and/or --legacy")
    ct.windll.user32.SetProcessDPIAware()
    output = args.output.resolve()
    output.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory() as home, subprocess.Popen(
        [sys.executable, ROOT / "scripts/native-ssh-fixture.py"], cwd=home,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as service:
        try:
            fixture = json.loads(service.stdout.readline())
            for run, exe in [(legacy, args.legacy), (native, args.native)]:
                if exe:
                    with tempfile.TemporaryDirectory(dir=home) as work:
                        run(Path(work), exe.resolve(), output, fixture,
                            dict(os.environ, TEMP=work, TMP=work, TMPDIR=work, PROMPT="Qterm$G"))
        finally:
            service.stdin.close()
            try:
                service.wait(timeout=10)
            except subprocess.TimeoutExpired:
                service.kill()


if __name__ == "__main__":
    main()
