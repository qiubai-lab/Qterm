"""Opt-in portable candidate lifecycle. Requires a Windows display and psutil.

Only run with trusted, locally built GPUI binaries. All launches have explicit,
private configuration roots. This does not install an OS service or shortcut.
"""
import argparse
import ctypes as ct
from ctypes import wintypes as win
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import zipfile

import psutil


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def windows(pid):
    ui = ct.windll.user32
    handles = []

    @ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
    def visit(hwnd, _):
        owner = win.DWORD()
        ui.GetWindowThreadProcessId(win.HWND(hwnd), ct.byref(owner))
        if owner.value == pid and ui.IsWindowVisible(win.HWND(hwnd)):
            rect = win.RECT()
            ui.GetClientRect(win.HWND(hwnd), ct.byref(rect))
            if rect.right >= 500 and rect.bottom >= 390:
                handles.append(win.HWND(hwnd))
        return True

    ui.EnumWindows(visit, 0)
    return handles


def check_titlebar(hwnd):
    """Exercise only the candidate HWND, without moving the user's cursor."""
    ui = ct.windll.user32
    HTCLIENT, HTCAPTION, HTMAXBUTTON = 1, 2, 9
    WM_NCMOUSEMOVE, WM_NCHITTEST = 0x00A0, 0x0084
    WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCLBUTTONDBLCLK = 0xA1, 0xA2, 0xA3

    def bounds():
        rect = win.RECT()
        require(ui.GetWindowRect(hwnd, ct.byref(rect)), "missing window bounds")
        return rect.left, rect.top, rect.right, rect.bottom

    def hit(x, expected):
        # Negative offsets start at the right edge of the client area.
        client = win.RECT()
        require(ui.GetClientRect(hwnd, ct.byref(client)), "missing client area")
        scale = ui.GetDpiForWindow(hwnd) / 96
        point = win.POINT(round(x * scale) + (client.right if x < 0 else 0), round(20 * scale))
        require(ui.ClientToScreen(hwnd, ct.byref(point)), "missing screen coordinates")
        screen = (point.y & 0xffff) << 16 | (point.x & 0xffff)
        # GPUI hit-tests the last pointer position against the rendered frame.
        # The frame can lag behind IsZoomed during a Windows size transition.
        for _ in range(60):
            ui.SendMessageW(hwnd, WM_NCMOUSEMOVE, 0, screen)
            actual = ui.SendMessageW(hwnd, WM_NCHITTEST, 0, screen)
            if actual == expected:
                return screen
            time.sleep(.03)
        raise RuntimeError(f"titlebar x={x}: expected {expected}, got {actual}")

    original = bounds()
    hit(44, HTCAPTION)  # Qterm brand
    hit(150, HTCLIENT)  # workspace tab
    hit(236, HTCLIENT)  # add workspace
    hit(-143, HTCLIENT)  # pin
    for button in (True, False):
        for maximize in (True, False):
            space = hit(280, HTCAPTION)
            if button:
                pos = hit(-63, HTMAXBUTTON)
                ui.SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTMAXBUTTON, pos)
                ui.SendMessageW(hwnd, WM_NCLBUTTONUP, HTMAXBUTTON, pos)
            else:
                ui.SendMessageW(hwnd, WM_NCLBUTTONDBLCLK, HTCAPTION, space)
            for _ in range(100):
                time.sleep(.03)
                if bool(ui.IsZoomed(hwnd)) == maximize and (maximize or bounds() == original):
                    break
            else:
                raise RuntimeError(f"titlebar toggle failed: button={button}, maximize={maximize}")
    print("PASS: native drag regions, maximize/restore button and double-click", flush=True)


def launch(executable, profile, resize=False, titlebar=False):
    ui = ct.windll.user32
    placement = profile / "device/window-gpui.json"
    env = dict(os.environ, USERPROFILE=str(profile), HOME=str(profile),
               TEMP=str(profile), TMP=str(profile))
    child = subprocess.Popen([executable, "--config-dir", profile],
                             env=env, cwd=profile, stdin=subprocess.DEVNULL)
    observed = set()
    try:
        proc = psutil.Process(child.pid)
        for _ in range(200):
            require(child.poll() is None, "candidate exited during startup")
            descendants = proc.children(recursive=True)
            observed.update(descendants)
            names = [p.name().lower() for p in descendants if p.is_running()]
            require("msedgewebview2.exe" not in names and "node.exe" not in names,
                    "unexpected web child process")
            top = windows(child.pid)
            if top and "cmd.exe" in names and (profile / "device/onboarding-gpui.json").exists():
                break
            time.sleep(.1)
        else:
            raise RuntimeError("no native window with first-run marker and local shell")
        require(len(top) == 1, "expected one native window")
        hwnd = top[0]
        modules = {Path(m.path).name.lower() for m in proc.memory_maps()}
        require(not any("webview" in name or name in ("node.dll", "libcef.dll")
                        for name in modules), "unexpected WebView module")
        if resize:
            # Alter only this fixture's window. Never send global input.
            rect = win.RECT()
            require(ui.GetWindowRect(hwnd, ct.byref(rect)), "unable to read candidate bounds")
            w, h = rect.right - rect.left, rect.bottom - rect.top
            require(ui.SetWindowPos(hwnd, None, 0, 0, max(700, w - 143), max(460, h - 96),
                                    0x0002 | 0x0004 | 0x0010), "resize failed")
        time.sleep(.8)
        if titlebar:
            check_titlebar(hwnd)
        for _ in range(6):
            if child.poll() is not None:
                break
            if any(h.value == hwnd.value for h in windows(child.pid)):
                ui.PostMessageW(hwnd, 0x0010, 0, 0)  # WM_CLOSE
            try:
                child.wait(timeout=1)
            except subprocess.TimeoutExpired:
                pass
        require(child.wait(timeout=12) == 0, "candidate did not close normally")
        _, running = psutil.wait_procs(list(observed), timeout=5)
        require(not running, "a terminal child survived shutdown")
    finally:
        if child.poll() is None:
            child.terminate()
            child.wait(timeout=10)
    bounds = json.loads(placement.read_text(encoding="utf-8"))
    require(bounds["schemaVersion"] == 1, "missing window placement")
    return bounds["width"], bounds["height"]


def seed(profile):
    device = profile / "device"
    device.mkdir(parents=True)
    old = profile / "cache/web/legacy"
    old.parent.mkdir(parents=True)
    old.write_bytes(b"historical-cache")
    layout = {
        "type": "split", "id": "split", "direction": "horizontal", "ratio": .54,
        "first": {"type": "terminal", "blockId": "shell", "profileId": None,
                  "restoreDirectory": str(profile)},
        "second": {"type": "web", "blockId": "removed", "profileId": "old-host"},
    }
    doc = dict(schemaVersion=10, activeWorkspaceId="fixture", recentProfileIds=["old-host"],
               recentGitRepositories=[], workspaces=[dict(id="fixture", name="兼容工作区",
               activeBlockId="shell", layout=layout)])
    (device / "workspaces.json").write_text(json.dumps(doc), encoding="utf-8")


def main():
    if os.name != "nt":
        raise SystemExit("Windows only")
    ct.windll.user32.SetProcessDpiAwarenessContext(-4)  # Per-monitor v2
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path, help="locally built Windows x64 ZIP")
    parser.add_argument("--previous", type=Path, help="an earlier, trusted GPUI executable")
    args = parser.parse_args()
    archive = args.candidate.resolve()
    expected = Path(str(archive) + ".sha256").read_text(encoding="ascii").split()[0]
    require(hashlib.sha256(archive.read_bytes()).hexdigest() == expected, "SHA-256 mismatch")
    with tempfile.TemporaryDirectory(prefix="gpui-portable-") as home:
        root = Path(home).resolve()
        profile = root / "配置与工作区"
        seed(profile)
        with tempfile.TemporaryDirectory(dir=root) as previous:
            backup = Path(previous) / "qterm-desktop.exe"
            with tempfile.TemporaryDirectory(dir=root) as install:
                directory = Path(install).resolve()
                with zipfile.ZipFile(archive) as package:
                    for item in package.namelist():
                        require((directory / item).resolve().is_relative_to(directory),
                                "unsafe archive path")
                    package.extractall(directory)
                current = directory / archive.stem / "qterm-desktop.exe"
                shutil.copy2(args.previous or current, backup)
                first = launch(backup, profile, resize=True)
                print("First launch and resize", first, flush=True)
                second = launch(current, profile, titlebar=True)
                print("New installation restored", second, flush=True)
                require(all(abs(a - b) < 3 for a, b in zip(first, second)), "placement lost")
            require(not directory.exists(), "uninstall did not remove the candidate directory")
            again = launch(backup, profile)
            print("Rollback restored", again, flush=True)
            require(all(abs(a - b) < 3 for a, b in zip(first, again)), "rollback lost placement")
        doc = json.loads((profile / "device/workspaces.json").read_text(encoding="utf-8"))
        require(doc["schemaVersion"] == 10 and doc["workspaces"][0]["name"] == "兼容工作区",
                "workspace was replaced")
        require(doc["workspaces"][0]["layout"]["second"]["profileId"] == "old-host",
                "retired panel data was not preserved")
        require((profile / "cache/web/legacy").read_bytes() == b"historical-cache",
                "legacy cache changed")
        print("PASS: portable rollback, v10 profile, retired node, child cleanup, no WebView")


if __name__ == "__main__":
    main()
