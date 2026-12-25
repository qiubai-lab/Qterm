"""Exercise an isolated Tauri/xterm export against a local API-only server.

On Windows build qterm-server and run scripts/build-legacy-benchmark.py first.
Only the locally instrumented test binary is suitable here.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("local", ROOT / "scripts/test-server-local.py")
local = importlib.util.module_from_spec(spec)
spec.loader.exec_module(local)


def run(probe, tmp):
    work = tmp / "desktop"
    service = tmp / "server"
    work.mkdir()
    service.mkdir()
    file = service / "probe.txt"
    file.write_bytes(b"original\n")
    fixture = local.Fixture(service)
    try:
        for route in ["/", "/assets/index.js", "/index.html"]:
            fixture.request(route, status=404)
        master = secrets.token_urlsafe(24)
        fixture.login()
        recovery = fixture.api("/vault/recovery", "POST")["id"]
        key = fixture.api("/vault/recovery/" + recovery)
        (tmp / "fixture.key").write_bytes(key)
        fixture.api("/vault/initialize", "POST", {
            "recoveryId": recovery, "masterPassword": master, "savedRecovery": True,
        })
        fixture.api("/logout", "POST", status=204)
        data = dict(endpoint=fixture.origin, password=fixture.password, masterPassword=master,
                    cwd=str(service), path=str(file))
        env = dict(os.environ, QTERM_SMOKE_SCENE="remote", QTERM_BENCH_TEMP=str(work),
                   TEMP=str(work), TMP=str(work), TMPDIR=str(work), HOME=str(work),
                   USERPROFILE=str(work), WEBVIEW2_USER_DATA_FOLDER=str(work / "webview"))
        result = subprocess.run([probe, "--smoke"], cwd=work, env=env, text=True,
                                input=json.dumps(data) + "\n", encoding="utf-8", errors="replace",
                                stdout=subprocess.PIPE, timeout=120)
        events = [json.loads(line[13:]) for line in result.stdout.splitlines()
                  if line.startswith("QTERM_METRIC ")]
        for event in events:
            if event.get("event") == "failed":
                raise RuntimeError(event["description"])
        result.check_returncode()
        verified, = [e for e in events if e.get("event") == "remote-verified"]
        assert file.read_bytes() == b"legacy-write\n"
        fixture.login()
        fixture.api("/terminal-lock/unlock", "POST", {"masterPassword": master})
        assert fixture.api("/runtime/sessions") == []
        fixture.api("/logout", "POST", status=204)
        print("PASS: historical Tauri proxy, login, workspace, file read/write, lock, VT replay, "
              f"continued input and close ({verified['snapshotBytes']} snapshot bytes)")
    finally:
        fixture.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path,
                        default=ROOT / "desktop-gpui/target/legacy/qterm-legacy-bench.exe")
    binary = parser.parse_args().exe.resolve()
    if os.name != "nt" or binary.name != "qterm-legacy-bench.exe":
        parser.error("requires the instrumented Windows baseline")
    with tempfile.TemporaryDirectory(prefix="qterm-cross-client-") as root:
        run(binary, Path(root))
