"""Exercise the 1.0.3 exception without network or dependency downloads."""
import unittest
from unittest.mock import patch

import gpui_audit as audit


class AuditTest(unittest.TestCase):
    def setUp(self):
        self.issue = {
            "advisory": {"id": "RUSTSEC-2026-0724"},
            "package": {"name": "zbus", "version": "5.19.0",
                        "source": "registry+https://github.com/rust-lang/crates.io-index"},
        }
        self.findings = {"count": 1, "list": [self.issue]}

    @patch("gpui_audit.graph")
    def test_only_a_clean_report_or_the_exact_finding_can_pass(self, graph):
        audit.validate(0, {"count": 0, "list": []})
        for status, report in [(1, {"count": 0, "list": []}), (2, self.findings),
                               (0, self.findings), (1, {"count": 2, "list": [self.issue] * 2})]:
            with self.assertRaises(ValueError):
                audit.validate(status, report)
        for section, key in [("advisory", "id"), ("package", "name"),
                             ("package", "version"), ("package", "source")]:
            with patch.dict(self.issue[section], {key: "other"}), self.assertRaises(ValueError):
                audit.validate(1, self.findings)
        graph.assert_not_called()

    @patch("gpui_audit.subprocess.check_output")
    def test_affected_package_must_be_confined_to_linux_desktop(self, tree):
        def output(command, **kwargs):
            target = command[command.index("--target") + 1]
            app = command[command.index("-p") + 1]
            return f"{app} v1.0.3 (path)\n" + ("zbus v5.19.0 (*)\n" if target in affected else "")

        tree.side_effect = output
        affected = {audit.LINUX}
        with patch("builtins.print"):
            audit.validate(1, self.findings)
        self.assertEqual(tree.call_count, 5)
        for target in (*audit.DESKTOPS, "all"):
            affected = {audit.LINUX, target}
            with self.assertRaises(ValueError):
                audit.validate(1, self.findings)
        affected = set()
        with self.assertRaises(ValueError):
            audit.validate(1, self.findings)
        tree.side_effect = None
        for version in ("1.0.2", "1.0.4"):
            tree.return_value = f"qterm-desktop v{version}\nzbus v5.19.0\n"
            with self.assertRaises(ValueError):
                audit.graph("qterm-desktop", audit.LINUX)


if __name__ == "__main__":
    unittest.main()
