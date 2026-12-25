"""Use the reviewed macOS icon for packaging. Rebuild it only when the artwork changes."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from native_package import check, digest

FILES = ("Assets.car", "Qterm.icns")


def checksums(icons, compiled):
    paths = [icons / "icon-source.png", icons / "macos.icon.json"]
    paths.extend(compiled / name for name in FILES)
    return {path.name: digest(path) for path in paths}


def copy_icon(icons, resources):
    compiled = icons / "macos"
    expected = json.loads((compiled / "sha256.json").read_text(encoding="utf-8"))
    for name in FILES:
        shutil.copyfile(compiled / name, resources / name)
    check(checksums(icons, resources) == expected,
          "macOS icon checksum mismatch. Restore the reviewed files or rebuild and review the icon.")


def rebuild(icons):
    # Let macOS mask the full-bleed layer instead of adding a white tile around it.
    with tempfile.TemporaryDirectory(prefix="qterm-icon-") as tmp:
        icon = Path(tmp) / "Qterm.icon"
        (icon / "Assets").mkdir(parents=True)
        shutil.copyfile(icons / "macos.icon.json", icon / "icon.json")
        shutil.copyfile(icons / "icon-source.png", icon / "Assets/icon-source.png")
        compiled = Path(tmp) / "compiled"
        compiled.mkdir()
        subprocess.run([
            "xcrun", "actool", "--output-format", "human-readable-text",
            "--platform", "macosx", "--target-device", "mac", "--minimum-deployment-target", "11.0",
            "--app-icon", icon.stem, "--output-partial-info-plist", Path(tmp) / "icons.plist",
            "--compile", compiled, icon,
        ], check=True)
        # Only replace the checked-in files after actool produced both resources.
        for name in FILES:
            check((compiled / name).stat().st_size, f"Empty macOS icon resource: {name}")
        manifest = checksums(icons, compiled)
        destination = icons / "macos"
        destination.mkdir(exist_ok=True)
        for name in FILES:
            shutil.copyfile(compiled / name, destination / name)
        (destination / "sha256.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rebuild", action="store_true", required=True,
                        help="overwrite the macOS icon and checksums using Xcode 26 or later")
    parser.parse_args()
    rebuild(Path(__file__).resolve().parents[1] / "desktop-gpui/app/assets/icons")
