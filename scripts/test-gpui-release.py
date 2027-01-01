"""Release validation with disposable packages and simulated GitHub/GHCR responses."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import call, patch

import gpui_release as release
from native_package import digest


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "packages"
        self.root.mkdir()
        self.packages = []
        for suffix in ("macos-arm64.zip", "windows-x64.msi", "windows-x64.zip"):
            path = self.root / ("Qterm-GPUI-1.0.0-" + suffix)
            path.write_bytes(suffix.encode("ascii"))
            path.with_name(path.name + ".sha256").write_bytes(f"{digest(path)}  {path.name}\n".encode())
            self.packages.append(path)

    def verify(self):
        return release.verify_packages(self.root, "v1.0.0")

    def test_sorted_sums_and_exact_draft(self):
        files = self.verify()
        self.assertEqual(len(files), 7)
        self.assertEqual((self.root / "SHA256SUMS").read_text().splitlines(),
                         [f"{digest(path)}  {path.name}" for path in self.packages])
        assets = [dict(state="uploaded", name=p.name, digest="sha256:" + digest(p)) for p in files]
        draft = dict(draft=True, tag_name="v1.0.0", assets=assets)
        release.verify_draft(draft, "v1.0.0", files)
        for change in (dict(draft=False), dict(tag_name="v2.0.0"), dict(assets=assets[:-1]),
                       dict(assets=assets + assets[:1])):
            with self.assertRaises(ValueError):
                release.verify_draft({**draft, **change}, "v1.0.0", files)
        assets[0]["digest"] = "sha256:bad"
        with self.assertRaises(ValueError):
            release.verify_draft(draft, "v1.0.0", files)

    def test_wrong_version_extra_platform_and_missing_msi_are_rejected(self):
        with self.assertRaises(ValueError):
            release.verify_packages(self.root, "v1.0.1")
        extra = self.root / "Qterm-GPUI-1.0.0-macos-x64.zip"
        extra.touch()
        with self.assertRaises(ValueError):
            self.verify()
        extra.unlink()
        self.packages[1].unlink()
        with self.assertRaises(ValueError):
            self.verify()
        self.assertFalse((self.root / "SHA256SUMS").exists())

    def test_changed_package_or_wrong_checksum_filename(self):
        path = self.packages[0]
        path.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "Checksum"):
            self.verify()
        path.with_name(path.name + ".sha256").write_text(f"{digest(path)}  another.zip\n")
        with self.assertRaisesRegex(ValueError, "Checksum"):
            self.verify()

    def test_container_must_match_platform_revision_and_registry(self):
        image, sha = "ghcr.io/test/qterm", "a" * 40
        ref = image + "@sha256:" + "b" * 64
        info = dict(Os="linux", Architecture="amd64", RepoDigests=[ref],
                    Config={"Labels": {"org.opencontainers.image.revision": sha}})
        with patch.object(release, "run") as run, patch.object(release, "output") as output:
            output.return_value = json.dumps([info])
            self.assertEqual(release.tested_image(image, sha), ref)
            run.assert_called_once_with("docker", "pull", f"{image}:sha-{sha}")
            with self.assertRaises(ValueError):
                release.tested_image(image, "f" * 40)
            for change in (dict(Architecture="arm64"), dict(RepoDigests=["other@" + "a" * 64])):
                output.return_value = json.dumps([{**info, **change}])
                with self.assertRaises(ValueError):
                    release.tested_image(image, sha)

    def simulate_release(self, bad_tag=None):
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(self.root.parent)
        tag, sha = "v1.0.0", "a" * 40
        image = "ghcr.io/test/qterm"
        source = image + "@sha256:" + "b" * 64
        env = dict(GITHUB_REF_NAME=tag, GITHUB_SHA=sha, GITHUB_REPOSITORY="Test/Qterm")
        draft = subprocess.CompletedProcess([], 0, json.dumps(dict(isDraft=True, databaseId=1)))

        def output(*args):
            if args == ("gh", "api", "repos/Test/Qterm/releases/1"):
                assets = [dict(state="uploaded", name=p.name, digest="sha256:" + digest(p))
                          for p in self.root.iterdir()]
                return json.dumps(dict(draft=True, tag_name=tag, assets=assets))
            self.assertEqual(args[:-1], ("docker", "buildx", "imagetools", "inspect"))
            value = "c" * 64 if args[-1] == f"{image}:{bad_tag}" else "b" * 64
            return f"Digest: sha256:{value}"

        with (
            patch.dict(os.environ, env),
            patch.object(release.subprocess, "run", return_value=draft),
            patch.object(release, "tested_image", return_value=source) as tested,
            patch.object(release, "output", side_effect=output),
            patch.object(release, "run") as run,
            patch("builtins.print"),
        ):
            if bad_tag:
                with self.assertRaisesRegex(ValueError, "digest differs"):
                    release.main()
            else:
                release.main()
            tested.assert_called_once_with(image, sha)
        tags = [tag] if bad_tag == tag else [tag, "latest"]
        expected = [call("docker", "buildx", "imagetools", "create", "--prefer-index=false",
                         "--tag", f"{image}:{label}", source) for label in tags]
        if not bad_tag:
            expected.append(call("gh", "release", "edit", tag, "--notes-file", Path("release-notes.md"),
                                 "--draft=false", "--latest"))
        self.assertEqual(run.call_args_list[0].args[:4], ("gh", "release", "upload", tag))
        self.assertEqual(run.call_args_list[1:], expected)

    def test_release_promotes_one_tested_digest_to_version_and_latest(self):
        self.simulate_release()

    def test_wrong_version_digest_stops_before_latest_and_publication(self):
        self.simulate_release("v1.0.0")

    def test_wrong_latest_digest_leaves_release_in_draft(self):
        self.simulate_release("latest")


if __name__ == "__main__":
    unittest.main()
