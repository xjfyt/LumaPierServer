"""Offline release checks. Do not call GitHub or depend on archived artifacts."""

import importlib.util
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("release", Path(__file__).with_name("github-release.py"))
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


class ReleaseChecks(unittest.TestCase):
    def test_manifest_and_notes(self):
        release.release_inputs(json.loads(release.MANIFEST.read_text(encoding="utf8")))
        with self.assertRaises(SystemExit):
            release.release_notes("v0.1.0")
        with TemporaryDirectory() as folder, patch.object(release, "NOTES", Path(folder) / "03-beta9.md"):
            note = "# v0.1.0-beta.10\n\n## 一、使用\n\n## 二、验证\n"
            with self.assertRaises(SystemExit):
                release.release_notes("v0.1.0-beta.10")
            (Path(folder) / "05-beta10.md").write_text(note, encoding="utf8")
            self.assertEqual(release.release_notes("v0.1.0-beta.10"), note)
            (Path(folder) / "06-beta10.md").write_text(note, encoding="utf8")
            with self.assertRaises(SystemExit):
                release.release_notes("v0.1.0-beta.10")

    def test_reject_other_artifact_source(self):
        name, digest = "LumaPier-test", "sha256:" + "1" * 64
        build = {"id": 7, "commit": "a" * 40, "artifacts": {name: digest}}
        item = {"name": name, "expired": False, "digest": digest,
                "workflow_run": {"id": 8, "head_sha": build["commit"]}}
        with patch.object(release, "api", return_value={"artifacts": [item]}), self.assertRaises(SystemExit):
            release.fetch(None, build)

    def test_images_and_workspace_share_a_commit(self):
        images = {"id": 7, "commit": "a" * 40, "artifacts": {}}
        checks = {"id": 8, "commit": "a" * 40}
        runs = {"images": images, "checks": checks}
        with patch.object(release.subprocess, "run"):
            release.validate_sources(runs)
            with self.assertRaises(SystemExit):
                release.validate_sources({**runs, "checks": {**checks, "commit": "b" * 40}})
        with patch.object(release, "release_notes", return_value="notes"):
            for bad in ({"images": images}, {**runs, "checks": images}, {**runs, "full": checks}):
                with self.assertRaises(SystemExit):
                    release.release_inputs({"version": "v0.1.0-beta.10", "runs": bad})


if __name__ == "__main__":
    unittest.main()
