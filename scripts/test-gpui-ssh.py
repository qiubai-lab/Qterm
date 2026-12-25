"""Exercise loopback-only SSH trust and cancellation in a real GPUI window."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    root = Path(__file__).resolve().parents[1]
    exe = "qterm-desktop.exe" if os.name == "nt" else "qterm-desktop"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=root / "desktop-gpui/target/debug" / exe)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work, subprocess.Popen(
        [sys.executable, root / "scripts/native-ssh-fixture.py"],
        cwd=work, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
    ) as service:
        try:
            config = json.loads(service.stdout.readline())
            subprocess.run(
                [args.exe.resolve(), "--smoke"],
                text=True, cwd=work, timeout=135, check=True,
                env={**os.environ, "QTERM_SMOKE_SCENE": "ssh"},
                input="{port} {fingerprint} {password}\n".format(**config),
            )
        finally:
            service.stdin.close()
            try:
                service.wait(timeout=10)
            except subprocess.TimeoutExpired:
                service.kill()


if __name__ == "__main__":
    main()
