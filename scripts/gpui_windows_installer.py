"""Build, verify and install the per-user Qterm GPUI Preview MSI."""
import filecmp
import os
from pathlib import Path
import re
import stat
import subprocess
import tempfile
from xml.etree import ElementTree
from zipfile import ZipFile

PRODUCT = "Qterm GPUI Preview"
PAYLOAD = {
    "NativeExecutable": "qterm-desktop.exe",
    "LicenseFile": "LICENSE",
    "Instructions": "README.md",
    "DependencyList": "dependencies.json",
}
UPGRADE_ID = "9751E000-016E-4243-8795-88C93FC44934"
WIX_FILES = ("candle.exe", "light.exe", "dark.exe", "WixUIExtension.dll")


def wix_versions(root, prefix):
    """Match only versioned WiX 3 directories, with 3.14 ahead of 3.9."""
    versions = []
    for path in root.glob(prefix + "*"):
        suffix = path.name[len(prefix):]
        if re.fullmatch(r"[0-9]+(?:\.[0-9]+)*", suffix):
            versions.append((tuple(map(int, suffix.split("."))), path))
    for _, path in sorted(versions, reverse=True):
        yield path


def wix_candidates():
    if home := os.environ.get("WIX"):
        yield Path(home) / "bin"
        yield Path(home)
    # Only search absolute PATH entries. A partial install must not hide a later one.
    for entry in os.environ.get("PATH", "").split(os.pathsep):
        path = Path(entry.strip('"'))
        if path.is_absolute():
            yield path

    for key in ("ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"):
        root = Path(os.environ.get(key, ""))
        if root.is_absolute():
            for path in wix_versions(root, "WiX Toolset v3."):
                yield path / "bin"
    local = Path(os.environ.get("LOCALAPPDATA", ""))
    if local.is_absolute():
        # Older Windows builds may have cached the standalone WiX binaries.
        yield from wix_versions(local / "tauri", "WixTools3")


def toolset(directory):
    # An explicit --wix-bin must not silently select another installation.
    candidates = (directory,) if directory is not None else wix_candidates()
    for candidate in candidates:
        try:
            if all((candidate / name).is_file() for name in WIX_FILES):
                return candidate.resolve()
        except OSError:
            # A stale or inaccessible PATH entry need not block local discovery.
            if directory is not None:
                raise
    if directory is not None:
        raise ValueError(f"Incomplete WiX 3 toolset at {directory}. Expected {', '.join(WIX_FILES)}.")
    raise ValueError("WiX 3 tools not found. Install WiX 3, set WIX to its installation root "
                     "or pass --wix-bin <directory>.")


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
    if (product is None or product.get("Name") != PRODUCT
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
            or registration.get("Value") != PRODUCT):
        raise ValueError("Missing GPUI notification registration")
    guards = {item.text for item in product.findall("{*}Condition")}
    upgrade = product.find("{*}MajorUpgrade")
    install = product.find(".//{*}Directory[@Id='LocalAppDataFolder']/{*}Directory")
    if ("Installed OR NOT ALLUSERS" not in guards or install is None
            or install.get("Name") != PRODUCT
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


def install_folder():
    local = Path(os.environ.get("LOCALAPPDATA", ""))
    if not local.is_absolute() or not local.is_dir():
        raise ValueError("Expected an absolute LOCALAPPDATA directory")
    return local / PRODUCT


def registered_folder():
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Qterm\GPUI Preview") as key:
            return Path(winreg.QueryValueEx(key, "Location")[0])
    except FileNotFoundError:
        return None


def check_destination(folder):
    """Only replace files owned by the Preview MSI, never a portable copy."""
    existing = set()
    for path in [folder, *(folder / name for name in PAYLOAD.values())]:
        try:
            info = path.lstat()
        except FileNotFoundError:
            continue
        expected = stat.S_ISDIR if path == folder else stat.S_ISREG
        if (not expected(info.st_mode)
                or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
            raise ValueError(f"Unexpected link or file type at {path}")
        if path != folder:
            existing.add(path)

    if existing and registered_folder() != folder:
        raise ValueError(f"Refusing to overwrite files outside a registered {PRODUCT} installation at {folder}")

    binary = folder / PAYLOAD["NativeExecutable"]
    if binary in existing:
        # Windows denies write access to a loaded executable. Open without
        # truncating or writing, and ignore same-named Dev or portable builds.
        try:
            with binary.open("r+b"):
                pass
        except PermissionError as error:
            raise ValueError(f"Quit {PRODUCT} and check write access to {binary} before retrying.") from error


def install_msi(msi, folder, timeout=None):
    """Run the preverified MSI without closing applications or rebooting."""
    # An existing app may have started during the build.
    check_destination(folder)
    package = msi.with_suffix(".zip")
    if not package.is_file() or package.is_symlink():
        raise ValueError(f"Missing companion ZIP for {msi}")
    executable = Path(os.environ["SystemRoot"]) / "System32/msiexec.exe"
    with tempfile.NamedTemporaryFile(prefix="qterm-install-", suffix=".log", delete=False) as file:
        log = Path(file.name)
    result = subprocess.run([executable, "/i", msi, "/qn", "/norestart",
                             "MSIRESTARTMANAGERCONTROL=DisableShutdown", "/L*v", log], timeout=timeout)
    if result.returncode not in (0, 1641, 3010):
        raise RuntimeError(f"msiexec exited with code {result.returncode}. "
                           f"Check {log} for details. In-place downgrades are blocked.")
    if result.returncode:
        print(f"Windows Installer reported success. Restart Windows to finish installing {PRODUCT}.")
    else:
        # Compare bytes, since source builds can have the same version number.
        with ZipFile(package) as archive:
            for name in PAYLOAD.values():
                path = folder / name
                if not path.is_file() or path.read_bytes() != archive.read(f"{msi.stem}/{name}"):
                    raise RuntimeError(f"Installed file differs from the verified build: {path}. Check {log}.")
        print(f"Installed {folder}\nOpen {PRODUCT} from the Start menu.")
    log.unlink(missing_ok=True)
