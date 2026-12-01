import hashlib
import json
import tarfile
import tempfile
import unittest
from pathlib import Path

from package import pack


class PackageTests(unittest.TestCase):
    def test_theme_digest(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            file = pack(
                "iwe-tide",
                output,
                [],
                None,
                output,
                "iwe-code/iwe-code-packages",
                False,
            )
            record = json.loads(next(output.glob("*.catalog.json")).read_text())
            self.assertEqual(
                record["sha256"], hashlib.sha256(file.read_bytes()).hexdigest()
            )
            self.assertEqual(json.loads(file.read_bytes())["id"], record["id"])

    def test_language_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            file = pack(
                "vue", output, [], None, output, "iwe-code/iwe-code-packages", True
            )
            with tarfile.open(file) as archive:
                manifest = json.load(archive.extractfile("manifest.json"))
                profile = archive.extractfile("assets/language.json").read()
            self.assertEqual(
                manifest["digests"]["assets/language.json"],
                hashlib.sha256(profile).hexdigest(),
            )
            self.assertEqual(
                json.loads(profile)["routes"][0]["languages"], {"vue": "vue"}
            )
            self.assertFalse(list(output.glob("*.catalog.json")))

    def test_native_package_requires_real_binary(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            with self.assertRaises(FileNotFoundError):
                pack(
                    "next",
                    output,
                    ["linux-x86_64"],
                    None,
                    output,
                    "iwe-code/iwe-code-packages",
                    True,
                )
            self.assertFalse(list(output.iterdir()))
