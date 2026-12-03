import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from package import package_selection
from publish import digest, publish


class Remote:
    def __init__(self):
        self.releases = {}
        self.data = {}
        self.fail_on = None
        self.uploads = []

    def list(self):
        return self.releases

    def create(self, tag, record, revision, directory):
        assert tag not in self.releases
        self.releases[tag] = {"draft": True, "target_commitish": revision, "assets": []}

    def upload(self, tag, path):
        if path.name == self.fail_on:
            raise RuntimeError("interrupted")
        assert (tag, path.name) not in self.data
        self.uploads.append((tag, path.name))
        self.data[tag, path.name] = path.read_bytes()
        self.releases[tag]["assets"].append({"name": path.name, "digest": digest(path)})

    def read_record(self, tag, name, directory):
        return json.loads(self.data[tag, name])

    def finish(self, tag):
        self.releases[tag]["draft"] = False


def stage(directory, name):
    asset = directory / f"{name}-0.1.0.iwe-language"
    asset.write_bytes(name.encode())
    tag = f"{name}-v0.1.0"
    record = {
        "id": name, "version": "0.1.0",
        "description": {"en": name}, "url": f"https://example.test/{tag}/{asset.name}",
        "sha256": hashlib.sha256(asset.read_bytes()).hexdigest(),
    }
    (directory / f"{tag}.catalog.json").write_text(json.dumps(record))
    return tag


class PublishTests(unittest.TestCase):
    def test_batch_excludes_theme(self):
        packages = Path(__file__).resolve().parents[1] / "packages"
        signed = set(package_selection("all-signed"))
        expected = {path.parent.name for path in packages.glob("*/language.json")}
        expected.add("iwe-counter")
        self.assertEqual(signed, expected)
        for package in ("css", "scss", "less", "astro", "react-native", "react-native-unistyles", "styled-components", "emotion"):
            self.assertIn(package, signed)
        self.assertIn("iwe-counter", package_selection("all-signed"))
        self.assertNotIn("iwe-tide", package_selection("all-signed"))
        self.assertEqual(package_selection("vue"), ["vue"])

    def test_resume_published_and_partial_releases(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            first, second = (stage(directory, name) for name in ["angular", "vue"])
            remote = Remote()
            remote.fail_on = f"{second}.catalog.json"
            with self.assertRaises(RuntimeError):
                publish(directory, "revision", remote)
            self.assertFalse(remote.releases[first]["draft"])
            self.assertTrue(remote.releases[second]["draft"])
            remote.fail_on = None
            with self.assertRaisesRegex(ValueError, "original workflow run"):
                publish(directory, "different-revision", remote)
            publish(directory, "revision", remote)
            self.assertFalse(remote.releases[second]["draft"])
            self.assertEqual(len(remote.uploads), 4)
            publish(directory, "revision", remote)
            self.assertEqual(len(remote.uploads), 4)

    def test_published_migration_reuses_the_verified_copy_and_keeps_original_records(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            tag = stage(directory, "vue")
            path = directory / f"{tag}.catalog.json"
            original = json.loads(path.read_bytes())
            remote = Remote()
            publish(directory, "old", remote)
            old_archive = directory / "vue-0.1.0.iwe-language"
            copy = directory / "vue-0.1.0.qiwe-language"
            copy.write_bytes(old_archive.read_bytes())
            remote.upload(tag, copy)
            canonical = dict(original, url=f"https://github.com/qiwe-code/qiwe-code-packages/releases/download/{tag}/{copy.name}")
            with tempfile.TemporaryDirectory() as temp:
                migrated = Path(temp) / f"{tag}.qiwe.catalog.json"
                migrated.write_text(json.dumps(canonical))
                remote.upload(tag, migrated)
            path.write_text(json.dumps(canonical))
            publish(directory, "new", remote)
            self.assertEqual(len(remote.uploads), 4)
            self.assertEqual(remote.read_record(tag, path.name, directory), original)
            path.write_text(json.dumps(dict(canonical, url=f"https://example.net/{copy.name}")))
            with self.assertRaisesRegex(ValueError, "Published release conflicts"):
                publish(directory, "new", remote)

    def test_conflicting_digest_leaves_existing_release_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            tag = stage(directory, "vue")
            remote = Remote()
            publish(directory, "revision", remote)
            release = remote.releases[tag]
            release["assets"][0]["digest"] = "sha256:other"
            with self.assertRaisesRegex(ValueError, "Published release conflicts"):
                publish(directory, "revision", remote)
            release["draft"] = True
            with self.assertRaisesRegex(ValueError, "Existing draft asset differs"):
                publish(directory, "revision", remote)
            self.assertTrue(release["draft"])
            self.assertEqual(len(remote.uploads), 2)
