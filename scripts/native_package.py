"""Inspect Cargo runtime graphs and verify native candidate archives."""
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import sys
import tarfile
from zipfile import ZipFile, ZIP_DEFLATED

TARGETS = {
    "x86_64-pc-windows-msvc": "windows-x64",
    "x86_64-unknown-linux-gnu": "linux-x64",
    "x86_64-apple-darwin": "macos-x64",
    "aarch64-apple-darwin": "macos-arm64",
}
FORBIDDEN = {"tauri", "wry", "tao", "webview2-com", "webkit2gtk", "webkit2gtk-sys", "webview2-com-sys"}


def check(condition, problem):
    if not condition:
        raise ValueError(problem)


def runtime_metadata(workspace, target, name, forbidden=()):
    args = ["cargo", "metadata", "--locked", "--format-version=1", "--filter-platform", target]
    doc = json.loads(subprocess.check_output(args, cwd=workspace, encoding="utf-8"))
    packages = {p["id"]: p for p in doc["packages"]}
    app, = [p for p in packages.values() if p["name"] == name]
    tree = {n["id"]: n["deps"] for n in doc["resolve"]["nodes"]}
    pending, seen, notices = [app["id"]], set(), []
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        pkg = packages[current]
        check(pkg["name"] not in FORBIDDEN and pkg["name"] not in forbidden,
              f"Unexpected dependency in {name}: {pkg['name']}")
        if pkg["source"] is not None or pkg["name"] == "zed-xim":
            notices.append({k: pkg[k] for k in ("name", "version", "license", "repository")})
        pending.extend(d["pkg"] for d in tree[current]
                       if any(k["kind"] is None for k in d["dep_kinds"]))
    notices.sort(key=lambda item: (item["name"], item["version"]))
    version = app["version"]
    check(re.fullmatch(r"\d+\.\d+\.\d+", version), "Expected three-part preview version")
    return version, Path(doc["target_directory"]), notices


def verify_machine(path, name):
    with path.open("rb") as src:
        head = src.read(64)
        if name.startswith("windows"):
            check(head.startswith(b"MZ"), "Expected PE")
            src.seek(struct.unpack_from("<I", head, 60)[0])
            check(src.read(6) == b"PE\0\0\x64\x86", "Expected x64 PE")
        elif name.startswith("linux"):
            check(head.startswith(b"\x7fELF\x02\x01") and head[18:20] == b">\0",
                  "Expected x64 ELF")
        else:
            cpu = 0x0100000c if name.endswith("arm64") else 0x01000007
            check(struct.unpack_from("<II", head) == (0xfeedfacf, cpu), "Expected native Mach-O")


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as src:
        while block := src.read(1024 * 1024):
            sha.update(block)
    return sha.hexdigest()


def linux_permissions(item, binary):
    # Cross-build hosts such as Windows have no POSIX executable bits.
    item.uid = item.gid = 0
    item.uname = item.gname = "root"
    item.mode = 0o755 if item.isdir() or Path(item.name).name == binary else 0o644
    return item


def pack(folder, archive, unpack, binary):
    """Extract only this invocation's private, self-generated archive."""
    if archive.name.endswith(".tar.gz"):
        with tarfile.open(archive, "w:gz") as out:
            out.add(folder, arcname=folder.name, filter=lambda item: linux_permissions(item, binary))
        with tarfile.open(archive, "r:gz") as src:
            for item in src:
                check(item.isfile() or item.isdir(), "Unexpected archive member")
                check(Path(item.name).parts[0] == folder.name and ".." not in Path(item.name).parts,
                      "Invalid package path")
                if item.name == f"{folder.name}/{binary}":
                    check(item.mode == 0o755, "Linux binary must be executable")
                check(not item.mode & 0o022, "Writable package entry")
                if sys.version_info >= (3, 12):
                    src.extract(item, unpack, filter="data")
                else:
                    src.extract(item, unpack)
    elif sys.platform == "darwin":
        subprocess.run(["ditto", "-c", "-k", "--keepParent", folder, archive], check=True)
        subprocess.run(["ditto", "-x", "-k", archive, unpack], check=True)
    else:
        with ZipFile(archive, "w", compression=ZIP_DEFLATED, compresslevel=9) as out:
            for path in sorted(folder.rglob("*")):
                if path.is_file():
                    out.write(path, path.relative_to(folder.parent))
        with ZipFile(archive) as src:
            check(src.testzip() is None, "Invalid preview archive")
            src.extractall(unpack)
    for path in folder.rglob("*"):
        if path.is_file():
            check(digest(path) == digest(unpack / path.relative_to(folder.parent)),
                  f"Mismatch after unpacking {path.name}")


def save_candidate(package, destination):
    checksum = package.with_name(package.name + ".sha256")
    # Keep LF on every platform, including macOS with Xcode's Python 3.9.
    checksum.write_bytes(f"{digest(package)}  {package.name}\n".encode("ascii"))
    for file in package, checksum:
        file.replace(destination / file.name)
    print(destination / package.name)
