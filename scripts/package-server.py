"""Build a local x64 API-only test bundle. No installation or publication."""
import argparse
import json
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import tempfile

from native_package import TARGETS, check, pack, runtime_metadata, save_candidate, verify_machine

ROOT = Path(__file__).resolve().parents[1]
CRATES = ROOT / "crates"
LINUX = "x86_64-unknown-linux-gnu"
WINDOWS = "x86_64-pc-windows-msvc"
CLIENT_ONLY = {"gpui", "gpui_platform", "qterm-client", "qterm-runtime", "qterm-desktop",
               "qterm-clipboard", "qterm-xim", "zed-xim"}


def metadata(target):
    return runtime_metadata(CRATES, target, "qterm-server", forbidden=CLIENT_ONLY)


def smoke(candidate, platform):
    # Exercise the packaged subcommand without launching a listener or
    # accessing a profile. The synthetic password and hash stay in memory.
    result = subprocess.run([candidate, "hash-password"], input=secrets.token_bytes(24).hex(),
                            capture_output=True, text=True, timeout=25, check=True)
    check(result.stdout.startswith("$argon2id$"), "Unexpected hash-password output")
    if platform == "linux-x64":
        linked = subprocess.check_output(["ldd", candidate], text=True).lower()
        check(not any(term in linked for term in ("not found", "webkit", "webview", "node.so")),
              "Missing or unexpected Linux runtime library")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--check-graphs", action="store_true", help="Check both host dependency graphs")
    group.add_argument("--cross-linux", action="store_true", help="Use Cargo Zigbuild for Linux x64")
    args = parser.parse_args()
    if args.check_graphs:
        if args.output:
            parser.error("--output is unused with --check-graphs")
        for target in (LINUX, WINDOWS):
            version, _, notices = metadata(target)
            print(f"{TARGETS[target]} {version}: {len(notices)} third-party runtime dependencies")
        return

    rust = subprocess.check_output(["rustc", "-vV"], cwd=CRATES, text=True)
    target = LINUX if args.cross_linux else re.search(r"(?m)^host: (\S+)", rust)[1]
    if target not in (LINUX, WINDOWS):
        parser.error("API test bundles currently target Windows and Linux x64")
    platform = TARGETS[target]
    binary = "qterm-server.exe" if target == WINDOWS else "qterm-server"
    version, out, notices = metadata(target)
    command = ["cargo", "zigbuild" if args.cross_linux else "build",
               "--release", "--locked", "-p", "qterm-server"]
    if args.cross_linux:
        command.extend(["--target", f"{LINUX}.2.35"])
    subprocess.run(command, cwd=CRATES, check=True)
    executable = (out / target if args.cross_linux else out) / "release" / binary
    verify_machine(executable, platform)
    destination = (args.output or out / "candidates").resolve()
    destination.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=destination) as temp:
        stage = Path(temp)
        bundle = stage / f"Qterm-Server-{version}-{platform}"
        bundle.mkdir()
        shutil.copy2(executable, bundle / binary)
        shutil.copy2(CRATES / "qterm-server/README.md", bundle / "README.md")
        shutil.copy2(ROOT / "LICENSE", bundle / "LICENSE")
        (bundle / "dependencies.json").write_text(json.dumps(notices, indent=2) + "\n",
                                                   encoding="utf-8", newline="\n")
        archive = stage / (bundle.name + (".tar.gz" if target == LINUX else ".zip"))
        unpack = stage / "verify"
        unpack.mkdir()
        pack(bundle, archive, unpack, binary)
        candidate = unpack / bundle.name / binary
        verify_machine(candidate, platform)
        if args.cross_linux:
            print("Cross build only. Run the server acceptance tests on Linux.")
        else:
            smoke(candidate, platform)
        print(f"Verified {platform} with {len(notices)} third-party dependencies")
        save_candidate(archive, destination)


if __name__ == "__main__":
    main()
