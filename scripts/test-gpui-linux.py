#!/usr/bin/env python3
"""Check a trusted Linux release archive's launcher, profile and rollback on a private X server."""
import argparse
import ctypes as ct
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import time

APP = "dev.qterm.gpui"


def check(value, message):
    if not value:
        raise RuntimeError(message)


def wait(name, condition):
    for _ in range(250):
        result = condition()
        if result:
            return result
        time.sleep(.08)
    raise RuntimeError("Timed out waiting for " + name)


def paths(home):
    data = home / ".local/share"
    return {
        "qterm-desktop": home / ".local/bin/qterm-desktop",
        f"{APP}.desktop": data / "applications" / f"{APP}.desktop",
        f"{APP}.png": data / "icons/hicolor/512x512/apps" / f"{APP}.png",
    }


def install(home, archive):
    # Copy only known regular files from the test archive. Do not follow
    # archive paths and never touch the developer's actual XDG directories.
    targets = paths(home)
    with tarfile.open(archive, "r:gz") as src:
        entries = [m for m in src if m.isfile() and Path(m.name).name in targets]
        check(len(entries) == len(targets) and len({m.name.split("/")[0] for m in entries}) == 1,
              "invalid archive layout")
        for item in entries:
            destination = targets.pop(Path(item.name).name)
            expected = 0o755 if destination.name == "qterm-desktop" else 0o644
            check(item.mode == expected, "unexpected permission bits")
            destination.parent.mkdir(parents=True, exist_ok=True)
            pending = destination.with_name(destination.name + ".pending")
            with pending.open("xb") as out, src.extractfile(item) as data:
                shutil.copyfileobj(data, out)
            pending.chmod(expected)
            pending.replace(destination)
    check(not targets, "missing launcher, icon or application")
    installed = paths(home)
    subprocess.run(["desktop-file-validate", installed[f"{APP}.desktop"]], check=True)
    icon = installed[f"{APP}.png"].read_bytes()
    check(icon[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack(">II", icon[16:24]) == (512, 512),
          "invalid launcher icon")
    check(shutil.which("qterm-desktop") == str(installed["qterm-desktop"]), "unexpected launcher")


def request_close(window):
    # Send WM_DELETE_WINDOW. XDestroyWindow would bypass the final save.
    class ClientMessage(ct.Structure):
        _fields_ = [("kind", ct.c_int), ("serial", ct.c_ulong), ("send", ct.c_int),
                    ("display", ct.c_void_p), ("window", ct.c_ulong),
                    ("message_type", ct.c_ulong), ("format", ct.c_int), ("data", ct.c_long * 5)]

    class Event(ct.Union):
        _fields_ = [("msg", ClientMessage), ("pad", ct.c_long * 24)]

    lib = ct.CDLL("libX11.so.6")
    lib.XOpenDisplay.restype = ct.c_void_p
    lib.XInternAtom.restype = ct.c_ulong
    display = ct.c_void_p(lib.XOpenDisplay(None))
    check(display.value, "missing private display")
    try:
        event = Event()
        event.msg.kind = 33  # ClientMessage
        event.msg.display = display
        event.msg.window = window
        event.msg.format = 32
        event.msg.message_type = lib.XInternAtom(display, b"WM_PROTOCOLS", 0)
        event.msg.data[0] = lib.XInternAtom(display, b"WM_DELETE_WINDOW", 0)
        check(lib.XSendEvent(display, ct.c_ulong(window), 0, ct.c_long(0), ct.byref(event)),
              "unable to request a graceful close")
        lib.XSync(display, 0)
    finally:
        lib.XCloseDisplay(display)


def launch(home, resize):
    device = home / ".qterm-gpui/device"
    marker = home / "started"
    marker.unlink(missing_ok=True)
    desktop = paths(home)[f"{APP}.desktop"]
    subprocess.run(["gio", "launch", desktop], cwd=home, check=True, timeout=12)

    def visible():
        cmd = ["xdotool", "search", "--onlyvisible", "--class", r"^dev\.qterm\.gpui$"]
        return subprocess.run(cmd, stdout=subprocess.PIPE, timeout=4).stdout.split()

    window, = wait("matching application WM_CLASS", visible)
    wait("terminal launch", marker.exists)
    if resize:
        subprocess.run(["xdotool", "windowsize", "--sync", window, "948", "585"],
                       check=True, timeout=8)
    time.sleep(.6)
    result = subprocess.check_output(["xdotool", "getwindowgeometry", "--shell", window])
    values = dict(part.split(b"=") for part in result.split())
    size = int(values[b"WIDTH"]), int(values[b"HEIGHT"])
    check(size == (948, 585), f"unexpected window size {size}")
    request_close(int(window))
    wait("closed native window", lambda: not visible())
    wait("exited shell", lambda: not Path("/proc", marker.read_text().strip()).exists())
    saved = json.loads((device / "window-gpui.json").read_text())
    check((saved["width"], saved["height"]) == size, "placement did not match the window")
    print("PASS: launcher, icon, shell, resize and saved bounds", size, flush=True)


def exercise(home, current, previous):
    check("xvfb-run." in os.environ.get("XAUTHORITY", "")
          and os.environ.get("DBUS_SESSION_BUS_ADDRESS"), "private X server and bus required")
    check(str(home) == os.environ["HOME"], "unexpected profile")
    previous = previous or current
    install(home, previous)
    launch(home, True)
    device = home / ".qterm-gpui/device"
    marker = device / "user-owned-test.txt"
    marker.write_text("preserve")
    install(home, current)
    launch(home, False)
    for item in paths(home).values():
        item.unlink()
    check(marker.read_text() == "preserve", "uninstall changed the profile")
    install(home, previous)
    launch(home, False)
    check(marker.read_text() == "preserve", "rollback changed the profile")
    print("PASS: per-user XDG upgrade, removal and rollback", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--previous", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="qterm-xdg-") as temp:
        home = Path(temp)
        shell = home / "shell"
        shell.write_text('#!/bin/sh\necho "$$" > "$HOME/started"\nexec cat\n')
        shell.chmod(0o700)
        env = dict(os.environ, HOME=temp, SHELL=str(shell), PATH=f"{home}/.local/bin:{os.environ['PATH']}",
                   XDG_CONFIG_HOME=str(home / ".config"), XDG_DATA_HOME=str(home / ".local/share"),
                   XDG_CACHE_HOME=str(home / ".cache"), XDG_RUNTIME_DIR=temp,
                   XDG_SESSION_TYPE="x11", LC_ALL="C.UTF-8")
        for name in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS",
                     "XMODIFIERS", "GPUI_X11_SCALE_FACTOR"):
            env.pop(name, None)
        worker = ("import runpy,sys; from pathlib import Path; "
                  "runpy.run_path(sys.argv[1])['exercise'](Path(sys.argv[2]),*sys.argv[3:])")
        subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1280x800x24 -nolisten tcp",
                        "dbus-run-session", "--", sys.executable, "-c", worker,
                        str(Path(__file__).resolve()), temp, str(args.archive.resolve(strict=True)),
                        str(args.previous.resolve(strict=True)) if args.previous else ""],
                       env=env, timeout=115, check=True)


if __name__ == "__main__":
    main()
