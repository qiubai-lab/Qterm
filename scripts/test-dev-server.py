"""Test local server setup without opening a listener or touching a real profile."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import dev_server as dev


class DevServerTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.password = self.root / ".server-secrets/password"
        for change in (patch.object(dev, "ROOT", self.root), patch.dict(os.environ, clear=True)):
            change.start()
            self.addCleanup(change.stop)

    def test_first_run_stores_only_hash_and_reuses_it(self):
        result = subprocess.CompletedProcess([], 0, b"$argon2id$fixture\n")
        with patch("sys.stdin.isatty", return_value=True), \
                patch("getpass.getpass", return_value="sample password"), \
                patch("subprocess.run", return_value=result) as run:
            env = dev.server_env()
            self.assertEqual(dev.server_env(), env)
        run.assert_called_once_with([*dev.SERVER, "hash-password"], cwd=self.root / "crates",
                                    input=b"sample password", stdout=subprocess.PIPE)
        self.assertEqual(self.password.read_bytes(), result.stdout)
        self.assertEqual(env["QTERM_PASSWORD_FILE"], str(self.password))
        self.assertEqual(env["QTERM_LISTEN"], "127.0.0.1:8080")
        self.assertEqual(env["QTERM_PUBLIC_ORIGIN"], "http://127.0.0.1:8080")
        self.assertEqual(env["QTERM_DATA_DIR"], str(self.root / ".server-data"))

    def test_custom_files_and_server_settings_bypass_setup(self):
        for key in ("QTERM_PASSWORD_FILE", "QTERM_PASSWORD_HASH_FILE"):
            with patch.dict(os.environ, {key: "other/login", "QTERM_LISTEN": "127.0.0.1:8181",
                                         "QTERM_PUBLIC_ORIGIN": "http://127.0.0.1:8181",
                                         "QTERM_DATA_DIR": str(self.root / "data")}), \
                    patch.object(dev, "setup_password") as setup:
                self.assertEqual(dev.server_env(), {**os.environ, key: str(self.root / "other/login")})
                setup.assert_not_called()

    def test_unattended_or_failed_setup_never_creates_a_password_file(self):
        with patch("sys.stdin.isatty", return_value=False), self.assertRaisesRegex(ValueError, "interactive"):
            dev.server_env()
        with patch("sys.stdin.isatty", return_value=True), \
                patch("getpass.getpass", side_effect=["a", "b", "short", "short"]), \
                patch("subprocess.run", return_value=subprocess.CompletedProcess([], 1, b"")) as run:
            with self.assertRaisesRegex(ValueError, "do not match"):
                dev.server_env()
            run.assert_not_called()
            with self.assertRaisesRegex(ValueError, "hash"):
                dev.server_env()
        self.assertFalse(self.password.exists())


if __name__ == "__main__":
    unittest.main()
