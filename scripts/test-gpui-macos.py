#!/usr/bin/env python3
"""Portable tests of the macOS installation guard and failure recovery. No native claims."""
import plistlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from gpui_macos_installer import APP_ID, APP_NAME, BINARY, inspect, native_check, rehearse


def fixture(root, version):
    bundle = root / version / APP_NAME
    exe = bundle / BINARY
    exe.parent.mkdir(parents=True)
    exe.write_text(version, encoding="ascii")
    res = bundle / "Contents/Resources"
    res.mkdir()
    (res / "Qterm.icns").touch()
    info = dict(CFBundleIdentifier=APP_ID, CFBundleExecutable=exe.name,
                CFBundleVersion=version, CFBundleShortVersionString=version,
                CFBundlePackageType="APPL", NSHighResolutionCapable=True,
                CFBundleIconFile="Qterm.icns")
    (bundle / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
    return bundle


class MacInstallTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.old = fixture(self.root, "0.7.3")
        self.new = fixture(self.root, "0.7.4")
        self.hits = []

    def verify(self, app, env):
        version = inspect(app)
        self.assertEqual(app, Path(env["HOME"]) / "Applications" / APP_NAME)
        self.assertEqual((app / BINARY).read_text(encoding="ascii"), version)
        self.hits.append(version)

    def test_replaces_restores_and_removes_only_the_private_copy(self):
        rehearse(self.root, self.new, self.old, self.verify)
        self.assertEqual(self.hits, ["0.7.3", "0.7.4", "0.7.3"])
        self.assertTrue(self.old.is_dir() and self.new.is_dir())
        self.assertFalse((self.root / "private home/Applications" / APP_NAME).exists())

    def test_lipo_takes_the_binary_before_the_architecture_list(self):
        binary = self.new / BINARY
        binary.chmod(0o755)
        with patch("platform.machine", return_value="arm64"), \
                patch("subprocess.run") as run, \
                patch("subprocess.check_output", side_effect=["", "Qterm GPUI 0.7.4"]):
            native_check(self.new, {}, verify_window=False)
        run.assert_any_call(["lipo", binary, "-verify_arch", "arm64"], check=True)

    def test_rejected_update_rolls_back_without_touching_the_profile(self):
        def refuse(app, env):
            self.verify(app, env)
            if self.hits[-1] == "0.7.4":
                raise ValueError("rejected update")

        with self.assertRaisesRegex(ValueError, "rejected update"):
            rehearse(self.root, self.new, self.old, refuse)
        self.assertEqual(self.hits, ["0.7.3", "0.7.4", "0.7.3"])
        home = self.root / "private home"
        self.assertEqual(inspect(home / "Applications" / APP_NAME), "0.7.3")
        self.assertEqual((home / ".qterm-gpui/device/owned-by-user").read_bytes(), b"preserve")

    def test_wrong_identity_and_missing_executable_are_rejected_before_install(self):
        path = self.new / "Contents/Info.plist"
        source = path.read_bytes()
        info = plistlib.loads(source)
        info["CFBundleIdentifier"] = "different"
        path.write_bytes(plistlib.dumps(info))
        with self.assertRaisesRegex(ValueError, "identity"):
            rehearse(self.root, self.new, self.old, self.verify)
        path.write_bytes(source)
        (self.new / BINARY).unlink()
        with self.assertRaisesRegex(ValueError, "binary"):
            inspect(self.new)
        self.assertEqual(self.hits, [])


if __name__ == "__main__":
    unittest.main()
