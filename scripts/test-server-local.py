#!/usr/bin/env python3
"""Real local PTY + HTTP acceptance, Linux/macOS/Windows; requires websockets and, on Windows, psutil.
Run after building qterm-server. Add --container to test qterm-server:local.
Set QTERM_TEST_CONTAINER_NETWORK=host to exercise Linux Compose-style networking
with a loopback-only listener. The default uses a published loopback port.
All data and listeners belong to an isolated fixture; no user credentials used.
"""
import argparse
import asyncio
import json
import os
from pathlib import Path
import re
import secrets
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

from websockets.legacy.client import connect
from websockets.exceptions import ConnectionClosed

if os.name == 'nt':
    import psutil

ROOT = Path(__file__).resolve().parent.parent
BINARY = Path(os.environ.get("QTERM_TEST_BINARY", ROOT / "crates/target/debug" / ("qterm-server.exe" if os.name == "nt" else "qterm-server")))


ACCESS_HELLO = {"version": 2, "capabilities": ["bootstrap", "ackBytes", "draftSplice", "bootstrapDelta", "eventStream", "directAttach", "draftManifest", "writeReceipts", "configSync"]}


class Fixture:
    def __init__(self, directory, container=False):
        # macOS temp roots can include /var -> /private/var. Upload tests must
        # not mistake that host alias for an allowed relative symlink traversal.
        self.directory = Path(directory).resolve()
        self.container = container
        self.windows = os.name == "nt" and not container
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            self.port = listener.getsockname()[1]
        self.origin = f"http://localhost:{self.port}"
        self.cookie = ""
        self.access_key = ""
        self.client_id = secrets.token_hex(16)
        self.password = secrets.token_urlsafe(24)
        password_file = self.directory / "password"
        password_file.write_text(self.password)
        self.container_name = "qterm-pty-test-" + secrets.token_hex(4)
        env = dict(os.environ)
        env.pop("QTERM_PASSWORD_HASH_FILE", None)
        env.update(QTERM_LISTEN=f"127.0.0.1:{self.port}", QTERM_PUBLIC_ORIGIN=self.origin,
                   QTERM_DATA_DIR=str(self.directory / "data"),
                   QTERM_PASSWORD_FILE=str(password_file))
        command = [str(BINARY)]
        if container:
            # Test-only password, mounted read-only in the development container.
            self.directory.chmod(0o755)
            password_file.chmod(0o644)
            network = ["-p", f"127.0.0.1:{self.port}:8080"]
            if os.environ.get("QTERM_TEST_CONTAINER_NETWORK") == "host":
                network = ["--network", "host", "-e", f"QTERM_LISTEN=127.0.0.1:{self.port}"]
            command = ["docker", "run", "--pull=never", "--rm", "--name", self.container_name,
                       *network, "-e", f"QTERM_PUBLIC_ORIGIN={self.origin}",
                       "-e", "QTERM_PASSWORD_FILE=/fixture/password", "-v", f"{self.directory}:/fixture:ro", os.environ.get("QTERM_TEST_IMAGE", "qterm-server:local")]
        with (self.directory / "server.log").open("wb") as log:
            self.process = subprocess.Popen(command, env=env, stdout=log, stderr=log)
        self.cwd = "/data/home" if container else str(self.directory)
        # Creating an isolated writable layer may take longer than native startup.
        for _ in range(1200 if container else 200):
            if self.process.poll() is not None:
                raise AssertionError((self.directory / "server.log").read_text())
            try:
                self.request("/healthz")
                return
            except OSError:
                time.sleep(0.05)
        self.close()
        raise AssertionError("server startup timed out")

    def request(self, path, method="GET", body=None, status=200, origin=None):
        data = json.dumps(body).encode() if body is not None else None
        request = urllib.request.Request(self.origin + path, data=data, method=method,
            headers={"Origin": origin or self.origin, "Cookie": self.cookie, "Content-Type":"application/json", "X-Qterm-Access":self.access_key,"X-Qterm-Client":self.client_id})
        try:
            response = urllib.request.urlopen(request, timeout=30)
        except urllib.error.HTTPError as error:
            response = error
        content = response.read()
        assert response.status == status, (path, response.status, content[:500])
        if response.headers.get("Set-Cookie"):
            self.cookie = response.headers["Set-Cookie"].split(";", 1)[0]
        return json.loads(content) if "application/json" in response.headers.get("Content-Type", "") else content

    def api(self, path, method="GET", body=None, **kwargs):
        return self.request("/api/v2" + path, method, body, **kwargs)

    def login(self):
        reply=self.api("/login", "POST", {"password":self.password,"clientId":self.client_id})
        assert reply["authenticated"], reply
        self.access_key=reply["accessKey"]

    def proof(self):
        return {"accessKey":self.access_key,"clientId":self.client_id}

    def close(self):
        children = []
        try:
            if self.windows and self.process.poll() is None:
                # The screen worker or ConPTY can briefly hold the log open
                # after the parent exits. Only observe this server's children.
                try:
                    children = psutil.Process(self.process.pid).children(recursive=True)
                except psutil.NoSuchProcess:
                    pass
        finally:
            self._stop_server()
        if children:
            _, survivors = psutil.wait_procs(children, timeout=5)
            if survivors:
                raise AssertionError(f"server children did not exit: {[p.pid for p in survivors]}")

    def _stop_server(self):
        if self.container:
            subprocess.run(["docker", "stop", "-t", "5", self.container_name], stdout=subprocess.DEVNULL, check=False)
        elif self.process.poll() is None:
            self.process.terminate()
        try:
            self.process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


async def receive(ws, timeout=15):
    value = await asyncio.wait_for(ws.recv(), timeout)
    if isinstance(value, bytes):
        await ws.send(json.dumps({"type":"ack", "bytes":len(value)}))
        return value
    return json.loads(value)


async def open_terminal(f):
    ws = await connect(f"ws://localhost:{f.port}/api/v2/local/sessions", origin=f.origin, extra_headers={"Cookie":f.cookie})
    await ws.send(json.dumps({**f.proof(),"version":2,"columns":90,"rows":30,"osc7Enabled":True,"initialDirectory":f.cwd}))
    ready = await receive(ws)
    assert ready["type"] == "ready", ready
    expected = Path(f.cwd) if f.container else Path(f.cwd).resolve()
    assert Path(ready["cwd"]) == expected, ready
    while True:
        value = await receive(ws)
        if isinstance(value, dict) and value.get("type") == "restored": break
    return ws


async def output_until(ws, pattern, timeout=20):
    output = b""
    try:
        deadline = time.monotonic() + timeout
        while not re.search(pattern, output):
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise asyncio.TimeoutError
            message = await receive(ws, min(15, remaining))
            if isinstance(message, bytes):
                output += message
            elif message.get("type") in ("error", "exit", "resync"):
                raise AssertionError(f"Terminal event while waiting for {pattern!r}: {message}; output tail={output[-2000:]!r}")
    except (asyncio.TimeoutError, ConnectionClosed) as error:
        raise AssertionError(f"Terminal {type(error).__name__} waiting for {pattern!r}; output tail={output[-2000:]!r}") from error
    return output


async def wait_for_child_exit(child):
    status_file = Path(f"/proc/{child}/stat")
    for _ in range(100):
        try:
            status = status_file.read_text()
        except (FileNotFoundError, ProcessLookupError):
            # procfs can lose the process during open/read, even after a
            # successful existence check. Both ENOENT and ESRCH mean it exited.
            return
        # The parenthesized comm field can contain spaces and parentheses.
        if status.rsplit(")", 1)[1].split()[0] == "Z":
            return
        await asyncio.sleep(0.05)
    raise AssertionError(f"explicit stop left the foreground process {child} alive")


async def verify(f):
    f.api("/local/capabilities", status=401)
    f.login()
    f.api("/local/files/list", "POST", {"path":f.cwd}, status=403, origin="https://attacker.invalid")
    capabilities = f.api("/local/capabilities")
    assert bool(capabilities["windowsPty"]) == f.windows
    # Disable the optional Bash-only mode so Windows exercises its normal cmd.exe.
    f.api("/settings/terminal", "PUT", {"historyFreeBashEnabled":False})
    ws = await open_terminal(f)
    # Headless terminal answers ConPTY queries even with no desktop attached.
    await ws.send(json.dumps({"type":"resize","columns":111,"rows":37}))
    if f.windows:
        # ConPTY emits cursor positioning, not necessarily CRLF. The complete
        # marker must come from `type`, never from the echoed input command.
        await ws.send(b"set QTERM_PROOF=local-pty\r")
        await ws.send(b"echo %QTERM_PROOF%-proof>pty-proof.txt\r")
        await ws.send(b"type pty-proof.txt\r")
        await output_until(ws, rb"local-pty-proof")
    else:
        await ws.send(b"printf 'local-%s-proof\\n' pty >pty-proof.txt; cat pty-proof.txt; stty size\r")
        await output_until(ws, rb"37 111\r?\n")
    filepath = str(Path(f.cwd) / "pty-proof.txt")
    document = f.api("/local/files/read", "POST", {"path":filepath})
    assert document["content"].strip() == "local-pty-proof", document
    f.api("/local/files/write", "POST", {"path":filepath,"content":"edited-through-api\n","expectedRevision":document["revision"]})
    await ws.send(b"type pty-proof.txt\r" if f.windows else b"cat pty-proof.txt\r")
    await output_until(ws, rb"edited-through-api" if f.windows else rb"edited-through-api\r?\n")
    pid = None
    if not f.windows and not f.container:
        await ws.send(b"printf 'shell-pid=%s\\n' $$; sleep 120\r")
        output = await output_until(ws, rb"shell-pid=([0-9]+)\r?\n")
        pid = int(re.search(rb"shell-pid=([0-9]+)", output)[1])
    children = []
    if pid and Path(f"/proc/{pid}/task/{pid}/children").exists():
        children = Path(f"/proc/{pid}/task/{pid}/children").read_text().split()
    f.api("/logout", "POST", status=204)
    await asyncio.wait_for(ws.wait_closed(), 10)
    if pid:
        os.kill(pid, 0)  # Logout revokes access but must preserve the process.
    f.login()
    for session in f.api("/runtime/sessions"):
        f.api("/runtime/sessions/" + session["sessionId"], "DELETE")
    if pid:
        for _ in range(100):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                break
            await asyncio.sleep(0.05)
        else:
            raise AssertionError("explicit stop left the local shell alive")
    for child in children:
        await wait_for_child_exit(child)
    f.api("/logout", "POST", status=204)
    f.api("/local/files/read", "POST", {"path":filepath}, status=401)
    f.login()
    ws = await open_terminal(f)
    await ws.send(json.dumps({"type":"close"}))
    await asyncio.wait_for(ws.wait_closed(), 10)
    print("PASS: local PTY input/output, cwd, resize, local file edit, origin/auth, logout retention, explicit close cleanup")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--container", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="qterm-local-") as directory:
        fixture = Fixture(directory, args.container)
        try:
            asyncio.run(verify(fixture))
        except Exception:
            print("server.log", (fixture.directory / "server.log").read_text(errors="replace")[-4000:], flush=True)
            raise
        finally:
            fixture.close()


if __name__ == "__main__":
    main()
