"""Build and verify independent GPUI preview bundles. Does not publish or install."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

import gpui_signing
from native_package import TARGETS, check, pack, runtime_metadata, save_candidate, verify_machine

ROOT = Path(__file__).resolve().parents[1]
DESKTOP = ROOT / "desktop-gpui"
ICONS = DESKTOP / "app/assets/icons"
APP_ID = "dev.qterm.gpui"


def command(*args, cwd=DESKTOP, **kwargs):
    return subprocess.run(args, cwd=cwd, check=True, **kwargs)


def output(*args):
    return command(*args, capture_output=True, text=True, encoding="utf-8").stdout.strip()


def metadata(target):
    version, out, notices = runtime_metadata(DESKTOP, target, "qterm-desktop")
    check(any(n["name"] == "gpui" for n in notices), "GPUI missing from package graph")
    return version, out, notices


def mac_app(directory, binary, version, args):
    from gpui_macos_icon import copy_icon
    from gpui_macos_installer import APP_NAME
    bundle = directory / APP_NAME
    contents = bundle / "Contents"
    executable = contents / "MacOS/qterm-desktop"
    executable.parent.mkdir(parents=True)
    (contents / "Resources").mkdir()
    shutil.copy2(binary, executable)
    copy_icon(ICONS, contents / "Resources")
    info = dict(CFBundleName=bundle.stem, CFBundleDisplayName=bundle.stem,
                CFBundleIdentifier=APP_ID, CFBundleExecutable=executable.name,
                CFBundlePackageType="APPL", CFBundleIconFile="Qterm.icns", CFBundleIconName="Qterm",
                CFBundleShortVersionString=version, CFBundleVersion=version,
                NSHighResolutionCapable=True, NSPrincipalClass="NSApplication",
                NSRequiresAquaSystemAppearance=False,
                LSApplicationCategoryType="public.app-category.developer-tools")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    command("plutil", "-lint", contents / "Info.plist")
    gpui_signing.sign_macos(bundle, args)
    return executable


def linux_launcher(directory):
    shutil.copy2(ICONS / "icon.png", directory / f"{APP_ID}.png")
    (directory / f"{APP_ID}.desktop").write_text(
        "[Desktop Entry]\nType=Application\nName=Qterm GPUI Preview\n"
        f"Icon={APP_ID}\nExec=qterm-desktop\nTerminal=false\nStartupWMClass={APP_ID}\n"
        "Categories=System;TerminalEmulator;\n", encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--verify-window", action="store_true", help="Run the unpacked --smoke test")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--msi", action="store_true", help="Also create a per-user Windows MSI")
    parser.add_argument("--wix-bin", type=Path, help="WiX 3 folder containing candle.exe")
    parser.add_argument("--cross-linux", action="store_true",
                        help="Build Linux x64 with Cargo Zigbuild and a preconfigured sysroot")
    parser.add_argument("--check-graphs", action="store_true",
                        help="Validate native runtime dependencies for all release targets without building")
    gpui_signing.add_options(parser)
    args = parser.parse_args()
    platform = "linux" if args.cross_linux else {"win32": "windows", "darwin": "macos"}.get(
        sys.platform, sys.platform)
    try:
        signed = gpui_signing.validate(args, platform)
    except ValueError as err:
        parser.error(str(err))
    if args.wix_bin and not args.msi:
        parser.error("--wix-bin requires --msi")
    if args.msi and (os.name != "nt" or args.cross_linux or args.check_graphs):
        parser.error("--msi requires native Windows packaging")
    if args.check_graphs:
        if args.cross_linux or args.verify_window or args.output:
            parser.error("--check-graphs cannot be combined with packaging options")
        for target, platform in TARGETS.items():
            version, _, notices = metadata(target)
            print(f"{platform} {version}: {len(notices)} third-party runtime dependencies", flush=True)
        return
    host = re.search(r"(?m)^host: (\S+)", output("rustc", "-vV"))[1]
    target = "x86_64-unknown-linux-gnu" if args.cross_linux else host
    name = TARGETS[target]
    check(name.startswith(platform + "-"), "Target does not match the packaging host")
    version, out, notices = metadata(target)
    check(not (args.cross_linux and args.verify_window), "Verify the Linux window on Linux")
    binary = "qterm-desktop.exe" if name.startswith("windows") else "qterm-desktop"
    if args.cross_linux:
        command("cargo", "zigbuild", "--locked", "--release", "-p", "qterm-desktop",
                "--target", f"{target}.2.35")
        executable = out / target / "release" / binary
    else:
        command("cargo", "build", "--locked", "--release", "-p", "qterm-desktop")
        executable = out / "release" / binary
    verify_machine(executable, name)
    folder = "signed-candidates" if signed else "candidates"
    destination = (args.output or out / folder).resolve()
    destination.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=destination) as temp:
        stage = Path(temp)
        bundle = stage / f"Qterm-GPUI-{version}-{name}"
        bundle.mkdir()
        shutil.copy2(ROOT / "LICENSE", bundle / "LICENSE")
        shutil.copy2(DESKTOP / "README.md", bundle / "README.md")
        if any(notice["name"] == "zed-xim" for notice in notices):
            shutil.copy2(DESKTOP / "vendor/zed-xim/LICENSE", bundle / "LICENSE-zed-xim")
        (bundle / "dependencies.json").write_text(json.dumps(notices, indent=2) + "\n", encoding="utf-8")
        if name.startswith("macos"):
            installed = mac_app(bundle, executable, version, args)
        else:
            installed = bundle / binary
            shutil.copy2(executable, installed)
            if args.windows_certificate:
                gpui_signing.sign_windows(installed, args)
            if name.startswith("linux"):
                linux_launcher(bundle)
        archive = stage / (bundle.name + (".tar.gz" if name.startswith("linux") else ".zip"))
        unpack = stage / "verify"
        unpack.mkdir()
        pack(bundle, archive, unpack, binary)
        candidate = unpack / installed.relative_to(stage)
        verify_machine(candidate, name)
        if args.windows_certificate:
            gpui_signing.verify_windows(candidate)
        if args.submit_for_notarization:
            gpui_signing.verify_notarized(candidate.parents[2])
        if not args.cross_linux:
            check(output(candidate, "--version") == f"Qterm GPUI {version}", "Version mismatch")
            if name.startswith("macos"):
                from gpui_macos_installer import exercise
                exercise(candidate.parents[2], verify_window=args.verify_window)
            if name.startswith("linux"):
                linked = output("ldd", candidate).lower()
                check(not any(term in linked for term in ("not found", "webkit", "webview", "node.so")),
                      "Missing or forbidden Linux runtime dependency")
            if args.verify_window:
                scenes = ["split", "parity", "git", "drag", "editor", "conflict"]
                if name.startswith("windows"):
                    scenes += ["resize", "resize"]
                for i, scene in enumerate(scenes):
                    env = dict(os.environ, QTERM_SMOKE_SCENE=scene)
                    if scene == "resize":
                        # Force a soft-wrapped prompt during the second drag.
                        env["PROMPT"] = ("Qterm" if i == len(scenes) - 2 else "p" * 65) + "$G"
                    command(candidate, "--smoke", cwd=unpack, timeout=65, env=env)
        artifacts = [archive]
        if args.msi:
            from gpui_windows_installer import build_msi
            msi = build_msi(bundle, version, ICONS / "icon.ico", args.wix_bin)
            if args.windows_certificate:
                gpui_signing.sign_windows(msi, args)
            artifacts.append(msi)
        if args.linux_signing_key:
            artifacts.append(gpui_signing.sign_linux(archive, args.linux_signing_key))
        print(f"Verified {name} with {len(notices)} third-party dependencies")
        for package in artifacts:
            save_candidate(package, destination)
        if args.cross_linux:
            print("Cross build only. Runtime and dynamic dependencies still require a Linux host.")


if __name__ == "__main__":
    main()
