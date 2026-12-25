"""Packaging tests. Optional real GnuPG run uses a private, temporary keyring."""
from argparse import ArgumentParser
from contextlib import redirect_stdout
import importlib.util
import io
from pathlib import Path
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch
from zipfile import ZipFile

import gpui_signing as signing
from native_package import digest


FP = "0123456789ABCDEF" * 2 + "12345678"
TSA = "https://timestamp.example.invalid/path"
DEV = "Developer ID Application: Qterm Test (0123456789)"


def options(*flags):
    parser = ArgumentParser()
    parser.add_argument("--check-graphs", action="store_true")
    signing.add_options(parser)
    return parser.parse_args(flags)


def packager():
    spec = importlib.util.spec_from_file_location("package_gpui", Path(__file__).with_name("package-gpui.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def linux_package(directory, *flags):
    # Exercise the CLI and real archive/verification/staging steps. Only the
    # Rust build is replaced. Never run the minimal ELF header fixture.
    module = packager()
    binary = directory / "x86_64-unknown-linux-gnu/release/qterm-desktop"
    binary.parent.mkdir(parents=True, exist_ok=True)
    binary.write_bytes(b"\x7fELF\x02\x01".ljust(18, b"\0") + b">\0" + bytes(44))
    with (
        patch.object(sys, "argv", ["package-gpui.py", "--cross-linux", *flags]),
        patch.object(module, "metadata", return_value=("0.0.1", directory, [])),
        patch.object(module, "output", return_value="host: x86_64-unknown-linux-gnu"),
        patch.object(module, "command"),
        redirect_stdout(io.StringIO()),
    ):
        module.main()


class SigningTest(unittest.TestCase):
    def test_macos_uses_reviewed_icon_files_without_invoking_asset_compiler(self):
        module = packager()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            binary = root / "qterm-desktop"
            binary.write_bytes(b"test")
            with patch.object(module, "command") as command, patch.object(signing, "sign_macos"):
                contents = module.mac_app(root, binary, "0.0.1", options()).parents[1]
            command.assert_called_once_with("plutil", "-lint", contents / "Info.plist")
            info = plistlib.loads((contents / "Info.plist").read_bytes())
            self.assertEqual(info["CFBundleIconName"], "Qterm")
            self.assertEqual(info["CFBundleIconFile"], "Qterm.icns")
            for name in ("Qterm.icns", "Assets.car"):
                self.assertEqual(digest(contents / "Resources" / name),
                                 digest(module.ICONS / "macos" / name))

    def test_macos_rejects_missing_modified_or_stale_icons_without_fallback(self):
        from gpui_macos_icon import copy_icon
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            icons = root / "icons"
            shutil.copytree(packager().ICONS, icons)
            for path in (icons / "macos/Assets.car", icons / "macos/Qterm.icns",
                         icons / "macos.icon.json", icons / "icon-source.png"):
                with self.subTest(name=path.name):
                    original = path.read_bytes()
                    path.write_bytes(b"changed")
                    with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                        copy_icon(icons, root)
                    path.write_bytes(original)
            (icons / "macos/Assets.car").unlink()
            with self.assertRaises(FileNotFoundError):
                copy_icon(icons, root)

    def test_unsigned_cli_uses_preview_only_and_failure_does_not_replace_previous_package(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            signed = root / "signed-candidates"
            signed.mkdir()
            prior = signed / "Qterm-GPUI-0.0.1-linux-x64.tar.gz"
            prior.write_bytes(b"previous")
            linux_package(root)
            preview = root / "candidates" / prior.name
            self.assertTrue(preview.exists())
            self.assertEqual(len(list(preview.parent.iterdir())), 2)
            original = digest(preview)
            with patch.object(signing, "sign_linux", side_effect=ValueError("failed verification")):
                with self.assertRaisesRegex(ValueError, "failed verification"):
                    linux_package(root, "--linux-signing-key", FP)
            self.assertEqual(digest(preview), original)
            self.assertEqual(list(signed.iterdir()), [prior])
            self.assertEqual(prior.read_bytes(), b"previous")

    def test_windows_signs_copies_before_wix_and_rejects_failed_installer_signature(self):
        module = packager()
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            original = out / "release/qterm-desktop.exe"
            original.parent.mkdir()
            header = b"MZ".ljust(60, b"\0") + b"@\0\0\0PE\0\0\x64\x86"
            original.write_bytes(header)
            stamp = b"test marker"
            steps = []

            def stage(file, args):
                steps.append(f"sign {file.suffix}")
                self.assertNotEqual(original, file)
                self.assertEqual(args.windows_certificate, FP)
                if file.suffix == ".msi" and reject:
                    raise ValueError("msi verification failed")
                file.write_bytes(file.read_bytes() + stamp)

            def extracted(file):
                steps.append("verify extracted")
                self.assertEqual(file.read_bytes(), header + stamp)

            def wix(bundle, *_):
                steps.append("build msi")
                file = bundle.with_name(bundle.name + ".msi")
                self.assertEqual((bundle / original.name).read_bytes(), header + stamp)
                file.write_bytes(b"msi")
                return file

            arguments = ["package-gpui.py", "--msi", "--windows-certificate", FP, "--windows-timestamp", TSA]
            signed = out / "signed-candidates"
            with (
                patch.object(sys, "argv", arguments),
                patch.object(module, "os", SimpleNamespace(name="nt")),
                patch.object(module, "sys", SimpleNamespace(platform="win32")),
                patch.object(module, "metadata", return_value=("0.0.1", out, [])),
                patch.object(module, "output", side_effect=["host: x86_64-pc-windows-msvc", "Qterm GPUI 0.0.1"] * 2),
                patch.object(module, "command"),
                patch.object(signing, "sign_windows", stage),
                patch.object(signing, "verify_windows", extracted),
                patch("gpui_windows_installer.build_msi", wix),
                redirect_stdout(io.StringIO()),
            ):
                reject = True
                with self.assertRaisesRegex(ValueError, "msi verification failed"):
                    module.main()
                self.assertEqual(list(signed.iterdir()), [])
                reject = False
                steps.clear()
                module.main()
            self.assertEqual(steps, ["sign .exe", "verify extracted", "build msi", "sign .msi"])
            self.assertEqual(original.read_bytes(), header)
            archive = next(signed.glob("*.zip"))
            with ZipFile(archive) as zipped:
                self.assertEqual(zipped.read(archive.stem + "/" + original.name), header + stamp)
            self.assertEqual(archive.with_suffix(".msi").read_bytes(), b"msi" + stamp)
            self.assertFalse((out / "candidates").exists())

    def test_reject_partial_identity_ambiguous_keys_and_cross_platform_flags(self):
        win = ["--windows-certificate", FP, "--windows-timestamp", TSA]
        darwin = ["--macos-identity", DEV]
        linux = ["--linux-signing-key", FP]
        for target, flags in (("windows", win), ("macos", darwin), ("linux", linux)):
            self.assertTrue(signing.validate(options(*flags), target))
            self.assertFalse(signing.validate(options(), target))
            with self.assertRaises(ValueError):
                signing.validate(options(*flags, "--check-graphs"), target)
        for target, flags in [
            ("windows", win[:2]), ("windows", win[2:]), ("windows", win + linux),
            ("windows", [*win[:-1], "https://a:password@example.invalid"]),
            ("windows", [*win[:-1], "file:///url"]), ("windows", [win[0], "ABCD", *win[2:]]),
            ("linux", [linux[0], ""]), ("linux", [linux[0], FP[:16]]), ("windows", linux),
            ("macos", ["--submit-for-notarization", "profile"]), ("linux", darwin),
            ("macos", ["--macos-identity", "-"]), ("macos", [*darwin, "--submit-for-notarization", " "]),
        ]:
            with self.subTest(target=target, flags=flags), self.assertRaises(ValueError):
                signing.validate(options(*flags), target)

    @patch("gpui_signing.subprocess.run")
    def test_windows_selected_certificate_timestamp_and_verification_are_mandatory(self, run):
        args = options("--windows-certificate", FP, "--windows-timestamp", TSA)
        for file in ("Qterm Desktop.exe", "Qterm GPUI.msi"):
            target = Path("stage") / file
            run.reset_mock()
            signing.sign_windows(target, args)
            first, second = run.call_args_list
            self.assertEqual(first.args[0][1:], ["sign", "/sha1", FP, "/fd", "SHA256", "/tr", TSA,
                                                 "/td", "SHA256", target])
            self.assertEqual(second.args[0][1:], ["verify", "/pa", "/all", "/tw", target])
            self.assertTrue(first.kwargs["check"] and second.kwargs["check"])
        run.side_effect = [None, subprocess.CalledProcessError(2, "signtool")]
        with self.assertRaises(subprocess.CalledProcessError):
            signing.sign_windows(target, args)

    @patch("gpui_signing.subprocess.run")
    def test_ad_hoc_and_developer_id_do_not_submit_without_opt_in(self, run):
        for flags in ((), ("--macos-identity", DEV)):
            run.reset_mock()
            signing.sign_macos(Path("preview.app"), options(*flags))
            sign, verify = run.call_args_list
            self.assertIn(DEV if flags else "-", sign.args[0])
            self.assertIn("--timestamp" if flags else "--timestamp=none", sign.args[0])
            self.assertEqual("runtime" in sign.args[0], bool(flags))
            self.assertIn("--verify", verify.args[0])
            self.assertEqual([v.args[0][0] for v in run.call_args_list], ["codesign"] * 2)

    @patch("gpui_signing.subprocess.run")
    def test_notarize_staple_then_validate_unpacked_bundle(self, run):
        source = Path("stage/package/Qterm GPUI.app")
        extracted = Path("verify/package/Qterm GPUI.app")
        args = options("--macos-identity", DEV, "--submit-for-notarization", "qterm-profile")
        run.return_value.stdout = b'{"status":"Accepted"}'
        signing.sign_macos(source, args)
        signing.verify_notarized(extracted)
        sign, verify, archive, submit, staple, validate, policy = [c.args[0] for c in run.call_args_list]
        self.assertEqual(sign[-1], source)
        self.assertEqual(verify[-1], source)
        self.assertEqual(archive[-2], source)
        self.assertEqual(submit[:4], ["xcrun", "notarytool", "submit", archive[-1]])
        self.assertIn("--wait", submit)
        self.assertEqual(staple, ["xcrun", "stapler", "staple", source])
        self.assertEqual(validate, ["xcrun", "stapler", "validate", extracted])
        self.assertEqual(policy, ["syspolicy_check", "distribution", extracted])
        for invalid in (b'{"status":"Invalid"}', b'{"status":"In Progress"}', b"{}"):
            run.reset_mock()
            run.return_value.stdout = invalid
            with self.assertRaises(ValueError):
                signing.sign_macos(source, args)
            self.assertEqual(run.call_count, 4)

    @patch("gpui_signing.subprocess.run")
    def test_detached_signature_requires_exact_key_and_explicit_data(self, run):
        src = Path("stage/qterm.tar.gz")
        valid = b"[GNUPG:] VALIDSIG " + FP.encode() + b" 2026-12-24 123\n"
        run.return_value.stdout = valid
        sig = signing.sign_linux(src, FP.lower())
        sign, verify = [c.args[0] for c in run.call_args_list]
        self.assertIn(FP.lower() + "!", sign)
        self.assertEqual(verify[-3:], ["--verify", sig, src])
        for invalid in (valid + valid, valid.replace(FP.encode(), b"A" * 40), b"[GNUPG:] GOODSIG ...\n"):
            run.return_value.stdout = invalid
            with self.assertRaises(ValueError):
                signing.verify_linux(src, sig, FP)

    @unittest.skipUnless(os.environ.get("QTERM_TEST_GPG") == "1", "requires isolated GnuPG")
    def test_real_gpg_round_trip_and_modified_payload(self):
        self.assertTrue(shutil.which("gpg") and shutil.which("gpgconf"))
        with tempfile.TemporaryDirectory(prefix="qt-gpg-") as folder:
            root = Path(folder).resolve()
            home = root / "private"
            home.mkdir(mode=0o700)
            gpg = Path(shutil.which("gpg"))
            isolated = str(home)
            if os.name == "nt" and gpg.with_name("msys-2.0.dll").exists():
                # Git for Windows' gpg-agent needs an MSYS socket path.
                isolated = subprocess.check_output([gpg.with_name("cygpath.exe"), "-au", home],
                                                   text=True).strip()
            with patch.dict(os.environ, GNUPGHOME=isolated):
                os.environ.pop("GPG_AGENT_INFO", None)
                actual = subprocess.check_output(["gpgconf", "--list-dirs", "homedir"], text=True)
                self.assertEqual(actual.strip(), isolated)
                try:
                    subprocess.run(["gpg", "--batch", "--pinentry-mode", "loopback",
                                    "--passphrase-fd", "0", "--quick-generate-key",
                                    "Qterm isolated test <test@example.invalid>",
                                    "ed25519", "sign", "1d"], check=True, input=b"\n")
                    listing = subprocess.check_output(["gpg", "--batch", "--with-colons",
                                                       "--list-secret-keys"], text=True)
                    keys = [r.split(":")[9] for r in listing.splitlines() if r.startswith("fpr:")]
                    self.assertEqual(len(keys), 1)
                    out = root / "test package"
                    linux_package(out, "--linux-signing-key", keys[0])
                    archive = out / "signed-candidates/Qterm-GPUI-0.0.1-linux-x64.tar.gz"
                    signature = archive.with_suffix(".gz.asc")
                    self.assertFalse((out / "candidates").exists())
                    for item in (archive, signature):
                        checksum = item.with_name(item.name + ".sha256")
                        self.assertEqual(checksum.read_text(), f"{digest(item)}  {item.name}\n")
                    signing.verify_linux(archive, signature, keys[0])
                    self.assertTrue(signature.read_bytes().startswith(b"-----BEGIN PGP SIGNATURE"))
                    with self.assertRaises(ValueError):
                        signing.verify_linux(archive, signature, FP)
                    archive.write_bytes(b"changed")
                    with self.assertRaises(subprocess.CalledProcessError):
                        signing.verify_linux(archive, signature, keys[0])
                finally:
                    subprocess.run(["gpgconf", "--homedir", isolated, "--kill", "gpg-agent"], check=True)


if __name__ == "__main__":
    unittest.main()
