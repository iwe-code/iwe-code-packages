import unittest
from unittest.mock import patch

from release_build import check_local_digest, select_build


class ReleaseBuildTests(unittest.TestCase):
    repo = "qiwe-code/qiwe-code-packages"
    revision = "a" * 40

    def fixture(self):
        run = {
            "workflow_id": 7, "id": 8, "event": "push", "head_branch": "main",
            "head_sha": self.revision, "conclusion": "success",
            "head_repository": {"full_name": self.repo}, "repository": {"full_name": self.repo},
        }
        names = ("macos-aarch64", "macos-aarch64-tests", "macos-x86_64",
                 "linux-x86", "linux-x86_64", "linux-aarch64", "windows-x86", "windows-x86_64")
        assets = [{"name": name, "expired": False} for name in names]
        return run, assets

    def test_requires_trusted_build_from_exact_commit(self):
        run, assets = self.fixture()
        for changes in (
            {"workflow_id": 5}, {"head_sha": "b" * 40}, {"event": "pull_request"},
            {"head_branch": "feature/test"}, {"head_repository": {"full_name": "other/repo"}},
            {"conclusion": "failure"}, {"repository": {"full_name": "other/repo"}},
        ):
            with self.subTest(changes=changes), patch(
                "release_build.api", side_effect=[{"id": 7}, dict(run, **changes)]
            ), self.assertRaisesRegex(ValueError, "provenance"):
                select_build(self.repo, self.revision, 8)
        with patch(
            "release_build.api", side_effect=[{"id": 7}, {"workflow_runs": [run]}, {"artifacts": assets}]
        ):
            identifier, files = select_build(self.repo, self.revision)
            self.assertEqual(identifier, 8)
            self.assertEqual(set(files), {item["name"] for item in assets})

    def test_rejects_expired_artifacts_and_unverified_digest(self):
        run, assets = self.fixture()
        assets[0]["expired"] = True
        with patch(
            "release_build.api", side_effect=[{"id": 7}, run, {"artifacts": assets}]
        ), self.assertRaisesRegex(ValueError, "expired"):
            select_build(self.repo, self.revision, 8)
        fingerprint = "sha256:" + "a" * 64
        check_local_digest(fingerprint, {"digest": fingerprint})
        with self.assertRaisesRegex(ValueError, "differs"):
            check_local_digest("sha256:" + "b" * 64, {"digest": fingerprint})
