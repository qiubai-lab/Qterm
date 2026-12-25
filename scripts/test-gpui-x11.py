#!/usr/bin/env python3
"""Exercise XIM, the clipboard and notifications on a private X server."""
import argparse
import base64
import ctypes as ct
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

# The app starts this program via its normal PTY launch. Files transport synthetic
# output only. No test string, including multiline paste, runs in a command shell.
SHELL = r'''#!/usr/bin/env python3
import os
from pathlib import Path
import select
import tty
tty.setraw(0)
root = Path.home()
if (root / "ready").exists():
    root = root / "second-shell"
    root.mkdir()
os.write(1, b"\x1b[?2004h")
root.joinpath("ready").touch()
number = 0
with root.joinpath("input").open("wb", buffering=0) as output:
    while True:
        item = root / f"event-{number}"
        if item.exists():
            os.write(1, item.read_bytes())
            number += 1
            root.joinpath(f"sent-{number}").touch()
        if select.select([0], [], [], .02)[0]:
            data = os.read(0, 65536)
            if not data:
                break
            output.write(data)
'''


def wait(name, predicate, seconds=10):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(.08)
    raise RuntimeError("Timed out waiting for " + name)


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def xdo(*arguments):
    result = subprocess.run(["xdotool", *arguments], stdout=subprocess.PIPE, timeout=6)
    return result.stdout.split()


def background():
    x11 = ct.CDLL("libX11.so.6")
    x11.XOpenDisplay.argtypes = [ct.c_char_p]
    x11.XOpenDisplay.restype = ct.c_void_p
    display = ct.c_void_p(x11.XOpenDisplay(None))
    require(display.value, "cannot connect to the private display")
    try:
        x11.XDefaultRootWindow.restype = ct.c_ulong
        root = ct.c_ulong(x11.XDefaultRootWindow(display))
        x11.XSetInputFocus(display, root, 1, ct.c_ulong(0))
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


def clipboard():
    result = subprocess.run(["xclip", "-selection", "clipboard", "-o"],
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=4)
    return result.stdout if result.returncode == 0 else None


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=4)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def xim_ready(process):
    # The service may have a PID and D-Bus name before its XIM selection
    # exists. GPUI looks up the owner only once when opening the display.
    require(process.poll() is None, "input service unavailable")
    x11 = ct.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ct.c_void_p
    x11.XInternAtom.restype = x11.XGetSelectionOwner.restype = ct.c_ulong
    display = ct.c_void_p(x11.XOpenDisplay(None))
    require(display.value, "cannot connect to the private display")
    try:
        atom = x11.XInternAtom(display, b"@server=fcitx", 1)
        return atom and x11.XGetSelectionOwner(display, ct.c_ulong(atom))
    finally:
        x11.XCloseDisplay(display)


def start_pinyin(root, env, trace):
    env.update(XMODIFIERS="@im=fcitx")
    config = root / "fcitx5"
    config.mkdir()
    (config / "profile").write_text("""[Groups/0]
Name=Default
Default Layout=us
DefaultIM=pinyin

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=pinyin
Layout=

[GroupOrder]
0=Default
""", encoding="utf-8")
    # Keep all dictionaries, daemon state and the D-Bus connection private.
    command = ["fcitx5", "-D", "--disable=wayland,waylandim,notificationitem,notifications"]
    if trace:
        command.extend(["--verbose", "xim=5"])
    # Synthetic fixture only. Keep protocol logs inside the private profile.
    with (root / "xim.log").open("wb") as log:
        return subprocess.Popen(command, env=dict(env, SHELL="/bin/sh"), stderr=log)


def check_handshake(root, cycles):
    log = (root / "xim.log").read_bytes()
    created = log.count(b"-- XIM_CREATE_IC")
    destroyed = log.count(b"-- XIM_DESTROY_IC")
    require(created >= cycles + 1, "missing Fcitx5 XIM_CREATE_IC trace or focus event")
    require(created == destroyed + 1, f"XIM contexts created {created}, destroyed {destroyed}")
    opened = log.find(b"-- XIM_OPEN")
    require(opened >= 0, "missing XIM_OPEN")
    early = log[:opened]
    for name in (b"SET_IC_VALUES", b"RESET_IC", b"CREATE_IC"):
        require(b"-- XIM_" + name not in early, "input context request before XIM_OPEN")
    print(f"PASS: XIM connection, created {created}, destroyed {destroyed}", flush=True)


def pinyin(root, window, emit, received, mode):
    def visible():
        return set(xdo("search", "--onlyvisible", "--name", ".*"))

    existing = visible()

    def candidate():
        for window in visible() - existing:
            bounds = dict(part.split(b"=") for part in xdo("getwindowgeometry", "--shell", window))
            if int(bounds[b"WIDTH"]) >= 50 and int(bounds[b"HEIGHT"]) >= 18:
                return int(bounds[b"X"]), int(bounds[b"Y"])
        return None

    def remote(*args):
        return subprocess.run(["fcitx5-remote", *args], stdout=subprocess.PIPE,
                              timeout=5).stdout.strip()

    emit(b"\x1b[4;4H")
    time.sleep(.12 if mode == "attach" else .45)
    # XIM attaches the context lazily at the first key. Activate it only
    # after observing a focused context, without toggling an active one off.
    def context_ready():
        xdo("key", "Shift_L")
        return remote() in (b"1", b"2")

    wait("XIM focus", context_ready)
    if mode == "attach":
        check_handshake(root, 0)
        return

    cycles = 20 if mode == "cycles" else 2
    for _ in range(cycles):
        background()
        time.sleep(.08)
        xdo("windowfocus", "--sync", window)
        time.sleep(.08)
        wait("XIM after window reactivation", context_ready)
    if mode == "cycles":
        check_handshake(root, cycles)
    remote("-o")
    remote("-s", "pinyin")
    wait("XIM activation", lambda: remote() == b"2")
    wait("pinyin engine", lambda: remote("-n") == b"pinyin")
    xdo("key", "--delay", "85", "n", "i", "h", "a", "o")
    first = wait("first candidate list", candidate)
    require(not received(), "uncommitted preedit reached the shell")
    xdo("key", "space")
    wait("single UTF-8 commit", lambda: received() == "你好".encode())
    wait("candidate closed", lambda: candidate() is None)

    emit(b"\x1b[13;28H")
    time.sleep(.45)
    xdo("key", "--delay", "85", "n", "i")
    second = wait("second candidate list", candidate)
    print("Candidate positions", first, second, flush=True)
    require(second[0] - first[0] > 60 and second[1] - first[1] > 50,
            "candidate did not track the terminal caret")
    xdo("key", "Escape")
    wait("composition cancellation", lambda: candidate() is None)
    # Move focus to the search field. A confirmed search query must never
    # become input to the shell below the overlay.
    xdo("key", "ctrl+shift+f")
    time.sleep(.4)
    xdo("key", "--delay", "85", "n", "i")
    search = wait("search candidate", candidate)
    print("Search candidate", search, flush=True)
    require(search[0] > first[0] + 120 and search[1] < second[1] - 30,
            "search reused terminal coordinates")
    xdo("key", "space")
    wait("search commit", lambda: candidate() is None)
    xdo("key", "Escape")
    time.sleep(.25)
    require(received() == "你好".encode(), "search or cancelled composition reached the shell")
    remote("-c")
    wait("latin keyboard", lambda: remote() == b"1")
    xdo("key", "z")
    wait("latin after cancellation", lambda: received() == "你好z".encode())
    print("PASS: XIM preedit, pinyin commit, candidate position and cancel", flush=True)
    switch_during_preedit(root, window, received, remote, candidate)


def switch_during_preedit(root, window, received, remote, candidate):
    xdo("key", "ctrl+shift+d")
    other = root / "second-shell/input"
    wait("second PTY", other.exists)
    bounds = dict(part.split(b"=") for part in xdo("getwindowgeometry", "--shell", window))
    width, height = int(bounds[b"WIDTH"]), int(bounds[b"HEIGHT"])

    def focus(portion):
        xdo("mousemove", "--window", window, str(int(width * portion)), str(int(height * .72)),
            "click", "1")
        time.sleep(.25)

    left = "你好za".encode()
    focus(.20)
    xdo("key", "a")
    wait("first pane", lambda: received() == left)
    right = b""
    for index in range(2):
        focus(.20)
        remote("-o")
        remote("-s", "pinyin")
        wait("pinyin activation", lambda: remote() == b"2")
        xdo("key", "--delay", "90", "n", "i", "h", "a", "o")
        wait("preedit before change of pane", candidate)
        focus(.72)
        wait("dismissed old candidate on pane switch", lambda: candidate() is None, seconds=3)
        require(received() == left and other.read_bytes() == right,
                "composition reached a shell after pane switch")
        require(remote() == b"2", "pane switch changed the input method")
        # The first new composition must not be lost or extend the previous one.
        xdo("key", "--delay", "100", "n", "i")
        wait("first new candidate", candidate)
        xdo("key", "Escape" if index else "space")
        wait("new composition dismissed", lambda: candidate() is None)
        if not index:
            right += "你".encode()
            wait("first Chinese commit on second PTY", lambda: other.read_bytes() == right)
        remote("-c")
        wait("latin keyboard", lambda: remote() == b"1")
        xdo("key", "b")
        right += b"b"
        wait("first ordinary key on second PTY", lambda: other.read_bytes() == right)
    require(received() == left, "unexpected bytes on first PTY")
    print("PASS: pane switch cancelled old XIM, fresh Chinese commit, cancel and Latin", flush=True)


def exercise(root, process, mode, app_name):
    count = 0

    def emit(payload):
        nonlocal count
        (root / "pending").write_bytes(payload)
        (root / "pending").rename(root / f"event-{count}")
        count += 1
        wait("PTY write", (root / f"sent-{count}").exists)

    def received():
        return (root / "input").read_bytes()

    wait("real PTY", (root / "ready").exists, 30)
    windows = wait("native window", lambda: xdo("search", "--onlyvisible", "--name", "Qterm"))
    xdo("windowfocus", "--sync", windows[0])
    time.sleep(.05 if mode == "attach" else .3)
    if mode != "clipboard":
        return pinyin(root, windows[0], emit, received, mode)
    marker = "Qterm 中文 e\u0301 👋".encode()
    emit(b"\x1b]52;c;" + base64.b64encode(marker) + b"\x07")
    wait("X11 clipboard UTF-8", lambda: clipboard() == marker)
    emit(b"\x1b]52;c;?\x07\x1b]52;c;bad!\x07\x1b]52;p;Zm9v\x07")
    time.sleep(.4)
    require(clipboard() == marker and not received(), "invalid OSC or clipboard query accepted")

    # Change the selection owner to an independent app before pasting.
    pasted = "中文 from xclip 🎁".encode()
    owner = subprocess.Popen(["xclip", "-quiet", "-selection", "clipboard", "-i"],
                             stdin=subprocess.PIPE, stderr=subprocess.DEVNULL)
    try:
        owner.stdin.write(pasted)
        owner.stdin.close()
        wait("external selection", lambda: clipboard() == pasted)
        xdo("key", "ctrl+v")
        expected = b"\x1b[200~" + pasted + b"\x1b[201~"
        wait("bracketed paste", lambda: received() == expected)
        time.sleep(.25)
        require(received() == expected, "unexpected duplicate paste")
        emit(b"\x1b]52;;\x1b\\")
        wait("cleared clipboard", lambda: clipboard() == b"")
    finally:
        stop(owner)
    print("PASS: native OSC 52, query refusal, UTF-8, external bracketed paste, clear", flush=True)

    large = b"x" * (1024 * 1024)
    emit(b"\x1b]52;c;" + base64.b64encode(large) + b"\x07")
    wait("1 MiB selection", lambda: clipboard() == large, 20)
    emit(b"\x1b]52;c;" + base64.b64encode(large + b"!") + b"\x07")
    time.sleep(.5)
    require(clipboard() == large, "oversized selection replaced valid content")

    multiline = b"one\r\ntwo\x1b[201~"
    emit(b"\x1b]52;c;" + base64.b64encode(multiline) + b"\x07")
    wait("multiline selection", lambda: clipboard() == multiline)
    xdo("key", "ctrl+v")
    time.sleep(.6)
    require(received() == expected, "multiline paste bypassed confirmation")
    xdo("key", "Escape")
    time.sleep(.3)
    require(received() == expected, "cancelled paste reached the PTY")
    xdo("key", "shift+Insert")
    time.sleep(.6)
    xdo("key", "Tab", "Return")
    expected += "\x1b[200~one\rtwo␛[201~\x1b[201~".encode()
    wait("confirmed multiline paste", lambda: received() == expected)
    print("PASS: 1 MiB, overflow refusal, confirmation, cancel and embedded escape", flush=True)

    # No notification daemon is required. Observe the actual request on a
    # private bus. Failing to deliver it must not interrupt subsequent input.
    background()
    time.sleep(.4)
    emit(b"\x1b]9;private-osc-content\x07")
    bus = root / "requests"
    wait("D-Bus Notify", lambda: "终端程序需要你关注".encode() in bus.read_bytes())
    require(app_name in bus.read_bytes(), "notification application name missing")
    require(b"private-osc-content" not in bus.read_bytes(), "hidden message leaked")
    xdo("windowfocus", "--sync", windows[0])
    xdo("key", "z")
    wait("focus restoration", lambda: received() == expected + b"z")
    require(process.poll() is None, "window closed unexpectedly")
    print("PASS: D-Bus redaction and input after focus restoration", flush=True)


def isolated(executable, mode):
    require("xvfb-run." in os.environ.get("XAUTHORITY", "")
            and os.environ.get("DBUS_SESSION_BUS_ADDRESS"), "private X server and bus required")
    with tempfile.TemporaryDirectory(prefix="qterm-x11-") as directory:
        root = Path(directory)
        version = subprocess.check_output([executable, "--version"])
        app_name = b"Qterm Dev" if version.startswith(b"Qterm Dev ") else b"Qterm GPUI Preview"
        shell = root / "fixture"
        shell.write_text(SHELL, encoding="utf-8")
        shell.chmod(0o700)
        profile = root / "profile"
        (profile / "device").mkdir(parents=True)
        (profile / "device/onboarding-gpui.json").write_text('{"schemaVersion":1}')
        env = dict(os.environ, HOME=directory, SHELL=str(shell), XDG_CONFIG_HOME=directory,
                   XDG_CACHE_HOME=directory, XDG_DATA_HOME=directory)
        with (root / "requests").open("wb") as log:
            rule = "type='method_call',interface='org.freedesktop.Notifications',member='Notify'"
            monitor = subprocess.Popen(["dbus-monitor", "--session", rule], stdout=log)
            service = None
            try:
                if mode != "clipboard":
                    service = start_pinyin(root, env, mode in ("attach", "cycles"))
                    wait("Fcitx XIM service", lambda: xim_ready(service), seconds=20)
                app = subprocess.Popen([executable, "--config-dir", profile], env=env, cwd=root)
                try:
                    exercise(root, app, mode, app_name)
                finally:
                    stop(app)
            finally:
                stop(monitor)
                if service is not None:
                    stop(service)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    default = Path(__file__).resolve().parents[1] / "desktop-gpui/target/debug/qterm-desktop"
    parser.add_argument("--exe", type=Path, default=default)
    parser.add_argument("--pinyin", action="store_true", help="Test XIM with a private Fcitx5")
    parser.add_argument("--xim-stress", type=int, default=0, metavar="N",
                        help="Trace N fresh XIM connections and 20 reactivations before a Pinyin test")
    args = parser.parse_args()
    if not 0 <= args.xim_stress <= 100:
        parser.error("--xim-stress expects 0 to 100 runs")
    env = dict(os.environ, XDG_SESSION_TYPE="x11", LC_ALL="C.UTF-8")
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(key, None)
    # The outer command always creates its own screen before any clipboard,
    # keyboard or focus operation. No desktop session is inherited.
    worker = ("import runpy,sys; runpy.run_path(sys.argv[1])"
              "['isolated'](sys.argv[2], sys.argv[3])")
    screen = "3840x2160" if "GPUI_X11_SCALE_FACTOR" in env else "1280x800"
    command = ["xvfb-run", "-a", "-s", f"-screen 0 {screen}x24 -nolisten tcp",
               "dbus-run-session", "--", sys.executable, "-c", worker,
               str(Path(__file__).resolve()), str(args.exe.resolve(strict=True))]
    modes = ["pinyin" if args.pinyin else "clipboard"]
    if args.xim_stress:
        modes = ["attach"] * args.xim_stress + ["cycles"]
    for mode in modes:
        subprocess.run([*command, mode], env=env, check=True, timeout=110)


if __name__ == "__main__":
    main()
