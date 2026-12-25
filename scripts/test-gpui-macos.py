#!/usr/bin/env python3
"""Portable tests of the macOS installation guard and failure recovery. No native claims."""
import plistlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import gpui_install_local as local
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

    def test_compiled_icon_requires_its_catalog_and_can_replace_an_icns_only_bundle(self):
        plist = self.new / "Contents/Info.plist"
        info = plistlib.loads(plist.read_bytes())
        info["CFBundleIconName"] = "Qterm"
        plist.write_bytes(plistlib.dumps(info))
        with self.assertRaisesRegex(ValueError, "icon catalog"):
            inspect(self.new)
        (self.new / "Contents/Resources/Assets.car").write_bytes(b"catalog")
        rehearse(self.root, self.new, self.old, self.verify)
        self.assertEqual(self.hits, ["0.7.3", "0.7.4", "0.7.3"])

    def test_process_check_rejects_running_app_and_lookup_errors(self):
        with patch("subprocess.check_output") as ps, patch("subprocess.run") as run:
            ps.return_value = f"{self.old / BINARY}\n"
            with self.assertRaisesRegex(ValueError, "Quit"):
                local.require_closed(self.old)
            run.assert_not_called()
            ps.return_value = "/Applications/Qterm.app/Contents/MacOS/Qterm\n"
            run.return_value = subprocess.CompletedProcess([], 1, "", "")
            local.require_closed(self.old)
            self.assertEqual(run.call_args.args[0][-1], self.old / BINARY)
            run.return_value = subprocess.CompletedProcess([], 0, "1234\n", "")
            with self.assertRaisesRegex(ValueError, "Quit"):
                local.require_closed(self.old)
            run.return_value = subprocess.CompletedProcess([], 1, "", "permission denied")
            with self.assertRaisesRegex(ValueError, "permission denied"):
                local.require_closed(self.old)


class LocalInstallTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.apps = self.root / "Applications with spaces"
        self.apps.mkdir()
        self.app = self.apps / APP_NAME
        self.previous = self.apps / "Qterm GPUI.app.previous"
        self.new = fixture(self.root, "0.7.4")
        closed = patch.object(local, "require_closed")
        self.closed = closed.start()
        self.addCleanup(closed.stop)

    def existing(self):
        fixture(self.root, "0.7.3").rename(self.app)

    def test_fresh_install_and_repeat_upgrade_leave_original_and_profiles_alone(self):
        self.assertEqual(APP_NAME, "Qterm GPUI.app")
        original = self.apps / "Qterm.app"
        original.mkdir()
        (original / "marker").write_bytes(b"original")
        profiles = [self.root / name for name in (".qterm", ".qterm-gpui", ".qterm-gpui-dev")]
        for profile in profiles:
            profile.mkdir()
            (profile / "marker").write_bytes(b"preserve")
        with patch.dict("os.environ", HOME=str(self.root)):
            local.replace_app(self.new, self.app, inspect)
            self.assertEqual(inspect(self.app), "0.7.4")
            self.closed.assert_not_called()
            (self.app / BINARY).write_bytes(b"before")
            local.replace_app(fixture(self.root, "0.7.4"), self.app, inspect)
        self.closed.assert_called_once_with(self.app)
        self.assertEqual((self.app / BINARY).read_bytes(), b"0.7.4")
        self.assertEqual(set(self.apps.iterdir()), {self.app, original})
        self.assertEqual((original / "marker").read_bytes(), b"original")
        for profile in profiles:
            self.assertEqual((profile / "marker").read_bytes(), b"preserve")

    def test_reject_foreign_app_and_occupied_backup(self):
        self.existing()
        self.previous.mkdir()
        with self.assertRaisesRegex(ValueError, "previous installation"):
            local.replace_app(self.new, self.app, inspect)
        self.previous.rmdir()
        plist = self.app / "Contents/Info.plist"
        info = plistlib.loads(plist.read_bytes())
        info["CFBundleIdentifier"] = "other.app"
        plist.write_bytes(plistlib.dumps(info))
        with self.assertRaisesRegex(ValueError, "identity"):
            local.replace_app(self.new, self.app, inspect)
        self.assertEqual((self.app / BINARY).read_bytes(), b"0.7.3")
        self.assertTrue(self.new.exists())

    @unittest.skipIf(sys.platform == "win32", "symlinks can require elevated privileges")
    def test_reject_dangling_link_and_link_to_a_real_app(self):
        for target in [self.root / "missing", fixture(self.root, "0.7.3")]:
            self.app.symlink_to(target)
            with self.assertRaisesRegex(ValueError, "symlink"):
                local.replace_app(self.new, self.app, inspect)
            self.assertTrue(self.app.is_symlink())
            self.app.unlink()

    def test_check_before_build_and_recheck_after_staging(self):
        self.existing()
        self.closed.side_effect = [None, ValueError("running")]
        local.check_destination(self.app)
        with self.assertRaisesRegex(ValueError, "running"):
            local.replace_app(self.new, self.app, inspect)
        self.assertEqual(inspect(self.app), "0.7.3")
        self.assertFalse(self.previous.exists())

    def test_failed_stage_or_final_verification_keeps_old_app(self):
        self.existing()
        for rejected in (self.new, self.app):
            def verify(path):
                inspect(path)
                if path == rejected:
                    raise ValueError("invalid signature")

            with self.assertRaisesRegex(ValueError, "invalid signature"):
                local.replace_app(self.new, self.app, verify)
            self.assertEqual(inspect(self.app), "0.7.3")
            self.assertFalse(self.previous.exists())

    def test_rename_error_restores_previous_gpui_app(self):
        self.existing()
        move = local.move_copy

        def fail_update(source, destination):
            if source == self.new:
                raise OSError("rename failed")
            move(source, destination)

        with patch.object(local, "move_copy", side_effect=fail_update):
            with self.assertRaisesRegex(OSError, "rename failed"):
                local.replace_app(self.new, self.app, inspect)
        self.assertEqual(inspect(self.app), "0.7.3")

    def test_restore_failure_keeps_backup_outside_staging(self):
        self.existing()
        move = local.move_copy

        def fail_restore(source, destination):
            if destination == self.app:
                raise OSError("cannot rename")
            move(source, destination)

        with patch.object(local, "move_copy", side_effect=fail_restore):
            with self.assertRaisesRegex(RuntimeError, "retained"):
                local.replace_app(self.new, self.app, inspect)
        self.assertEqual(inspect(self.previous), "0.7.3")

    def test_dry_run_and_failed_build_do_not_install(self):
        empty = self.root / "empty"
        with patch.object(sys, "platform", "darwin"), patch("subprocess.run") as run:
            local.install(empty, dry_run=True, verify_window=False)
            run.assert_not_called()
            self.assertFalse(empty.exists())
            self.existing()
            run.side_effect = subprocess.CalledProcessError(1, "build")
            with self.assertRaises(subprocess.CalledProcessError):
                local.install(self.apps, dry_run=False, verify_window=False)
            self.assertEqual(inspect(self.app), "0.7.3")
            self.assertFalse(self.previous.exists())


if __name__ == "__main__":
    unittest.main()
