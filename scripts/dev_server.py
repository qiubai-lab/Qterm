#!/usr/bin/env python3
"""Run Qterm Server locally with the same paths and defaults as make dev-server."""
import argparse
import getpass
import os
from pathlib import Path
import subprocess
import sys
import warnings

ROOT = Path(__file__).resolve().parents[1]
SERVER = ["cargo", "run", "--locked", "-p", "qterm-server", "--"]


def setup_password(path):
    if not sys.stdin.isatty():
        raise ValueError("Run mise run dev-server in an interactive terminal for first-time setup "
                         "or set QTERM_PASSWORD_FILE or QTERM_PASSWORD_HASH_FILE.")
    with warnings.catch_warnings():
        warnings.simplefilter("error", getpass.GetPassWarning)
        password = getpass.getpass("Set a Qterm Server login password (12-1024 UTF-8 bytes): ")
        if password != getpass.getpass("Confirm password: "):
            raise ValueError("Passwords do not match.")

    # Use the server's own validation and hashing. Never pass the password in argv.
    result = subprocess.run([*SERVER, "hash-password"], cwd=ROOT / "crates",
                            input=password.encode("utf-8"), stdout=subprocess.PIPE)
    if result.returncode or not result.stdout.startswith(b"$argon2id$"):
        raise ValueError("Could not create the login password hash.")
    path.parent.mkdir(mode=0o700, exist_ok=True)
    with open(path, "xb", opener=lambda name, flags: os.open(name, flags, 0o600)) as target:
        target.write(result.stdout)
    print(f"Saved the login password hash to {path}", flush=True)


def server_env():
    env = os.environ.copy()
    env.setdefault("QTERM_LISTEN", "127.0.0.1:8080")
    env.setdefault("QTERM_PUBLIC_ORIGIN", "http://127.0.0.1:8080")
    env.setdefault("QTERM_DATA_DIR", ".server-data")
    if not env.get("QTERM_PASSWORD_FILE") and not env.get("QTERM_PASSWORD_HASH_FILE"):
        path = ROOT / ".server-secrets/password"
        if not path.exists():
            setup_password(path)
        env["QTERM_PASSWORD_FILE"] = str(path)
    # Cargo runs in crates/, but relative overrides refer to the repository root.
    for key in ("QTERM_DATA_DIR", "QTERM_PASSWORD_FILE", "QTERM_PASSWORD_HASH_FILE"):
        if env.get(key):
            env[key] = str(ROOT / env[key])
    return env


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    try:
        sys.exit(subprocess.call(SERVER, cwd=ROOT / "crates", env=server_env()))
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, ValueError, EOFError, getpass.GetPassWarning) as error:
        parser.exit(1, f"dev-server: {error}\n")
