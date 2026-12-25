"""Create a per-user WiX 3 MSI from the exact, verified GPUI bundle."""
import filecmp
import os
from pathlib import Path
import re
import shutil
import subprocess
from xml.etree import ElementTree

PAYLOAD = {
    "NativeExecutable": "qterm-desktop.exe",
    "LicenseFile": "LICENSE",
    "Instructions": "README.md",
    "DependencyList": "dependencies.json",
}
UPGRADE_ID = "9751E000-016E-4243-8795-88C93FC44934"


def toolset(directory):
    if directory is None:
        home = os.environ.get("WIX")
        candle = shutil.which("candle.exe")
        if home:
            directory = Path(home, "bin")
        elif candle:
            directory = Path(candle).parent
    if directory is None or not all((directory / name).is_file() for name in (
        "candle.exe", "light.exe", "dark.exe", "WixUIExtension.dll"
    )):
        raise ValueError("Provide a WiX 3 bin directory via --wix-bin or WIX")
    return directory.resolve()


def license_rtf(path, license_file):
    # Preserve the text of the repository's license in the standard installer UI.
    text = license_file.read_text(encoding="utf-8")
    text = text.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")
    text = text.encode("cp1252")
    text = "".join(chr(b) if b < 128 else f"\\'{b:02x}" for b in text)
    body = text.replace("\n", "\\par\n")
    path.write_text(r"{\rtf1\ansi\ansicpg1252\fs18 " + body + "}", encoding="ascii")


def verify(tmp, wix, msi, bundle, version):
    # Inspect the cabinet and database without registering or installing anything.
    decompiled = tmp / "checked.wxs"
    expanded = tmp / "expanded"
    subprocess.run([wix / "dark.exe", "-nologo", "-sui", "-wx", "-x", expanded, msi, "-o", decompiled],
                   cwd=tmp, check=True)
    product = ElementTree.parse(decompiled).find("{*}Product")
    if (product is None or product.get("Name") != "Qterm GPUI Preview"
            or product.get("Version") != version
            or product.get("UpgradeCode", "").strip("{}").upper() != UPGRADE_ID):
        raise ValueError("Unexpected MSI product identity")
    package = product.find("{*}Package")
    if (package is None or package.get("Platform") != "x64"
            or package.get("InstallPrivileges") != "limited"
            or product.find(".//{*}Property[@Id='ALLUSERS']") is not None):
        raise ValueError("Expected a per-user x64 package")
    registration = product.find(".//{*}RegistryValue[@Name='DisplayName']")
    if (registration is None
            or registration.get("Key") != r"Software\Classes\AppUserModelId\dev.qterm.gpui"
            or registration.get("Value") != "Qterm GPUI Preview"):
        raise ValueError("Missing GPUI notification registration")
    guards = {item.text for item in product.findall("{*}Condition")}
    upgrade = product.find("{*}MajorUpgrade")
    install = product.find(".//{*}Directory[@Id='LocalAppDataFolder']/{*}Directory")
    if ("Installed OR NOT ALLUSERS" not in guards or install is None
            or install.get("Name") != "Qterm GPUI Preview"
            or upgrade is None or upgrade.get("AllowSameVersionUpgrades") != "yes"
            or any(rv.get("Root") != "HKCU" for rv in product.iterfind(".//{*}RegistryValue"))
            or product.find(".//{*}CustomAction") is not None):
        raise ValueError("Unexpected preview install scope, custom action or upgrade rules")
    files = {node.get("Id"): node.get("Name") for node in product.iterfind(".//{*}File")}
    if files != PAYLOAD:
        raise ValueError(f"Unexpected MSI files: {files}")
    for ident, filename in PAYLOAD.items():
        if not filecmp.cmp(expanded / "File" / ident, bundle / filename, shallow=False):
            raise ValueError(f"Installer payload mismatch: {filename}")


def build_msi(bundle, version, icon, wix_bin=None):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("WiX preview requires a numeric major.minor.patch version")
    wix = toolset(wix_bin)
    spec = Path(__file__).resolve().parents[1] / "desktop-gpui/packaging/windows/preview.wxs"
    tmp = bundle.parent / "installer"
    tmp.mkdir()
    license_file = tmp / "license.rtf"
    license_rtf(license_file, bundle / "LICENSE")
    msi = bundle.with_name(bundle.name + ".msi")
    obj = tmp / "preview.wixobj"
    subprocess.run([wix / "candle.exe", "-nologo", "-arch", "x64", "-wx",
                    f"-dBundle={bundle}", f"-dVersion={version}", f"-dIcon={icon}",
                    f"-dLicenseRtf={license_file}", "-out", obj, spec], cwd=tmp, check=True)
    # ICE61 warns about deliberately replacing equal-version previews. ICE91
    # assumes all-users installs, explicitly disallowed by the launch condition.
    # Keep all other ICE validation and treat warnings as errors.
    subprocess.run([wix / "light.exe", "-nologo", "-wx", "-sice:ICE61", "-sice:ICE91",
                    "-ext", "WixUIExtension",
                    "-cultures:en-us", "-out", msi, obj], cwd=tmp, check=True)
    verify(tmp, wix, msi, bundle, version)
    return msi
