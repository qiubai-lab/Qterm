#!/usr/bin/env python3
"""Exercise the local installer on temporary files without registering an MSI."""
import contextlib
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import gpui_install_local as local
import gpui_windows_installer as windows


class LocalInstallTest(unittest.TestCase):
    def setUp(self):
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        self.root = Path(stack.enter_context(tempfile.TemporaryDirectory())).resolve()
        stack.enter_context(patch.object(tempfile, "tempdir", str(self.root)))
        stack.enter_context(patch.object(sys, "platform", "win32"))
        stack.enter_context(patch.dict(os.environ, {
            "LOCALAPPDATA": str(self.root), "SystemRoot": str(self.root),
            "WIX": "", "PATH": "", "ProgramFiles(x86)": "", "ProgramFiles": "", "ProgramW6432": "",
        }))
        self.output = stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
        self.folder = self.root / "Qterm GPUI Preview"
        self.binary = self.folder / "qterm-desktop.exe"
        self.wix = self.create_wix(self.root / "WiX 3" / "bin")
        self.registered = stack.enter_context(patch.object(windows, "registered_folder", return_value=None))
        self.run = stack.enter_context(patch("subprocess.run"))
        self.msi = None

    def create_wix(self, directory):
        directory.mkdir(parents=True)
        for name in ["candle.exe", "light.exe", "dark.exe", "WixUIExtension.dll"]:
            (directory / name).touch()
        return directory

    def build(self, command, check):
        self.assertTrue(check)
        self.assertEqual(command[0], sys.executable)
        self.assertEqual(command[1].name, "package-gpui.py")
        self.assertIn("--msi", command)
        self.assertEqual(command[command.index("--wix-bin") + 1], self.wix)
        root = command[command.index("--output") + 1]
        self.assertEqual(list(root.iterdir()), [])
        self.msi = root / "Qterm-GPUI-1.0.1-windows-x64.msi"
        self.msi.touch()
        with ZipFile(self.msi.with_suffix(".zip"), "w") as bundle:
            for name in windows.PAYLOAD.values():
                bundle.writestr(f"{self.msi.stem}/{name}", b"new")

    def simulate(self, command, **kwargs):
        if command[0] == sys.executable:
            return self.build(command, **kwargs)
        self.assertEqual(command[:3], [self.root / "System32/msiexec.exe", "/i", self.msi])
        self.assertTrue(self.msi.is_file())
        self.assertIn("/qn", command)
        self.assertIn("/norestart", command)
        self.assertIn("MSIRESTARTMANAGERCONTROL=DisableShutdown", command)
        self.folder.mkdir(exist_ok=True)
        for name in windows.PAYLOAD.values():
            (self.folder / name).write_bytes(b"new")
        return subprocess.CompletedProcess(command, 0)

    def test_fresh_install_and_same_version_update_only_use_this_build(self):
        self.run.side_effect = self.simulate
        profile = self.root / ".qterm-gpui"
        profile.mkdir()
        marker = profile / "test"
        marker.write_bytes(b"preserve")
        local.install(None, False, True, self.wix)
        self.assertIn("--verify-window", self.run.call_args_list[0].args[0])
        self.assertFalse(self.msi.parent.exists())
        self.registered.return_value = self.folder
        self.binary.write_bytes(b"old")
        local.install(None, False, False, self.wix)
        self.assertNotIn("--verify-window", self.run.call_args_list[2].args[0])
        self.assertEqual(self.run.call_count, 4)
        self.assertEqual(self.binary.read_bytes(), b"new")
        self.assertEqual(marker.read_bytes(), b"preserve")
        self.assertFalse(list(self.root.glob("*.log")))

    def test_dry_run_checks_tools_without_building_or_creating_destination(self):
        with patch.dict(os.environ, WIX=str(self.wix.parent)):
            local.install(None, True, False)
        self.assertIn(str(self.folder), self.output.getvalue())
        self.assertFalse(self.folder.exists())
        (self.wix / "dark.exe").unlink()
        with self.assertRaisesRegex(ValueError, "WiX 3"):
            local.install(None, False, False, self.wix)
        self.run.assert_not_called()

    def test_install_automatically_passes_complete_cached_wix_to_build(self):
        cache = self.root / "tauri"
        self.create_wix(cache / "WixTools311")
        self.wix = self.create_wix(cache / "WixTools314")
        (self.create_wix(cache / "WixTools315") / "WixUIExtension.dll").unlink()
        self.run.side_effect = self.simulate
        local.install(None, False, False)
        self.assertIn(str(self.wix), self.output.getvalue())
        self.assertEqual(self.run.call_count, 2)

    def test_wix_precedence_and_incomplete_candidates(self):
        programs = self.root / "Program Files (x86)"
        os.environ["ProgramFiles(x86)"] = str(programs)
        self.create_wix(self.root / "tauri" / "WixTools314")
        self.create_wix(programs / "WiX Toolset v3.9" / "bin")
        standard = self.create_wix(programs / "WiX Toolset v3.14" / "bin")
        self.assertEqual(windows.toolset(None), standard)
        incomplete = self.create_wix(self.root / "partial")
        (incomplete / "dark.exe").unlink()
        os.environ["PATH"] = os.pathsep.join([str(incomplete), str(self.wix)])
        os.environ["WIX"] = str(self.root / "missing")
        self.assertEqual(windows.toolset(None), self.wix)
        os.environ["WIX"] = str(standard.parent)
        self.assertEqual(windows.toolset(None), standard)
        self.assertEqual(windows.toolset(self.wix), self.wix)
        with self.assertRaisesRegex(ValueError, "Incomplete WiX 3"):
            windows.toolset(incomplete)

    def test_unrelated_or_incomplete_cache_cannot_start_build(self):
        cache = self.root / "tauri"
        self.create_wix(cache / "WixTools414")
        self.create_wix(cache / "WixTools314-backup")
        (self.create_wix(cache / "WixTools314") / "light.exe").unlink()
        with self.assertRaisesRegex(ValueError, "WiX 3 tools not found"):
            local.install(None, False, False)
        self.run.assert_not_called()

    def test_refuses_unexpected_file_types_and_missing_companion_zip(self):
        self.folder.mkdir()
        self.binary.mkdir()
        with self.assertRaisesRegex(ValueError, "file type"):
            local.install(None, True, False, self.wix)
        self.binary.rmdir()
        with self.assertRaisesRegex(ValueError, "companion ZIP"):
            windows.install_msi(self.root / "build.msi", self.folder)
        self.run.assert_not_called()

    def test_macos_keeps_default_applications_directory_and_custom_paths(self):
        with patch.object(sys, "platform", "darwin"), patch.object(local, "install_macos") as install:
            local.install(None, True, False)
            install.assert_called_once_with(Path("/Applications"), True, False)
            local.install(self.root, False, True)
            install.assert_called_with(self.root, False, True)

    def test_wrong_platform_options_and_missing_destination(self):
        with self.assertRaisesRegex(ValueError, "--applications-dir"):
            local.install(self.root, False, False)
        with patch.dict(os.environ, LOCALAPPDATA=""):
            with self.assertRaisesRegex(ValueError, "LOCALAPPDATA"):
                local.install(None, False, False, self.wix)
        with patch.object(sys, "platform", "darwin"):
            with self.assertRaisesRegex(ValueError, "--wix-bin"):
                local.install(None, False, False, self.wix)
        with patch.object(sys, "platform", "linux"):
            with self.assertRaisesRegex(ValueError, "macOS and Windows"):
                local.install(None, False, False)
        self.run.assert_not_called()

    def test_refuses_portable_copy_and_locked_executable(self):
        self.folder.mkdir()
        self.binary.write_bytes(b"old")
        with self.assertRaisesRegex(ValueError, "registered"):
            local.install(None, False, False, self.wix)
        self.registered.return_value = self.folder
        with patch.object(Path, "open", side_effect=PermissionError):
            with self.assertRaisesRegex(ValueError, "Quit"):
                local.install(None, False, False, self.wix)
        self.assertEqual(self.binary.read_bytes(), b"old")
        self.run.assert_not_called()

    def test_destination_rechecked_before_msiexec(self):
        def changed(command, check):
            self.build(command, check)
            self.folder.mkdir()
            self.binary.write_bytes(b"portable")

        self.run.side_effect = changed
        with self.assertRaisesRegex(ValueError, "registered"):
            local.install(None, False, False, self.wix)
        self.run.assert_called_once()
        self.assertFalse(self.msi.parent.exists())

    def test_failed_or_ambiguous_build_cannot_start_installer(self):
        self.run.side_effect = subprocess.CalledProcessError(1, "build")
        with self.assertRaises(subprocess.CalledProcessError):
            local.install(None, False, False, self.wix)
        for count in [0, 2]:
            def build(command, check):
                root = command[command.index("--output") + 1]
                for i in range(count):
                    (root / f"Qterm-GPUI-1.0.{i}-windows-x64.msi").touch()

            self.run.side_effect = build
            with self.assertRaisesRegex(ValueError, "exactly one"):
                local.install(None, False, False, self.wix)
        self.assertEqual(self.run.call_count, 3)

    def test_msi_error_keeps_log_and_restart_required_is_success(self):
        msi = self.root / "build.msi"
        msi.with_suffix(".zip").touch()
        self.run.return_value = subprocess.CompletedProcess([], 1603)
        with self.assertRaisesRegex(RuntimeError, "1603") as error:
            windows.install_msi(msi, self.folder)
        log = self.run.call_args.args[0][-1]
        self.assertTrue(log.is_file())
        self.assertIn(str(log), str(error.exception))
        self.run.return_value = subprocess.CompletedProcess([], 3010)
        windows.install_msi(msi, self.folder)
        self.assertIn("Restart Windows", self.output.getvalue())

    def test_stale_executable_after_success_is_reported(self):
        def stale(command, **kwargs):
            result = self.simulate(command, **kwargs)
            if result:
                self.binary.write_bytes(b"old")
            return result

        self.run.side_effect = stale
        with self.assertRaisesRegex(RuntimeError, "differs"):
            local.install(None, False, False, self.wix)


if __name__ == "__main__":
    unittest.main()
