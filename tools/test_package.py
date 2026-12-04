import hashlib
import json
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from package import ROOT, pack


class PackageTests(unittest.TestCase):
    def test_catalog_contains_exact_dependencies_of_each_package(self):
        releases = {
            info["id"]: info for path in (ROOT / "packages").glob("*/release.json")
            if (info := json.loads(path.read_bytes()))
        }
        for package in releases.values():
            for dependency, version in package["dependencies"].items():
                with self.subTest(package=package["id"], dependency=dependency):
                    self.assertEqual(releases[dependency]["version"], version)

    def test_theme_digest(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            file = pack(
                "iwe-tide",
                output,
                [],
                None,
                output,
                "qiwe-code/qiwe-code-packages",
                False,
            )
            record = json.loads(next(output.glob("*.catalog.json")).read_text())
            self.assertEqual(
                record["sha256"], hashlib.sha256(file.read_bytes()).hexdigest()
            )
            self.assertEqual(json.loads(file.read_bytes())["id"], record["id"])

    def test_new_selector_keeps_the_released_identity_and_theme_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            original = pack("iwe-tide", output, [], None, output / "old", "org/packages", False)
            renamed = pack("qiwe-tide", output, [], None, output / "new", "org/packages", False)
            record = json.loads(next(original.parent.glob("*.catalog.json")).read_bytes())
            self.assertEqual(original.name, f"qiwe-tide-{record['version']}.json")
            self.assertEqual(original.name, renamed.name)
            self.assertEqual(original.read_bytes(), renamed.read_bytes())
            self.assertEqual(next(original.parent.glob("*.catalog.json")).read_bytes(),
                             next(renamed.parent.glob("*.catalog.json")).read_bytes())

    def test_new_signing_variable_reaches_a_legacy_signer(self):
        with tempfile.TemporaryDirectory() as tmp, patch("package.subprocess.run") as run:
            output = Path(tmp)
            with patch.dict("os.environ", {"QIWE_MODULE_SIGNING_KEY": "fixture"}, clear=True):
                pack("vue", output, ["linux-x86_64"], output / "editor", output, "org/packages", False)
            self.assertEqual(run.call_args.kwargs["env"]["IWE_MODULE_SIGNING_KEY"], "fixture")

    def test_language_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp)
            file = pack(
                "vue", output, ["linux-x86_64"], None, output, "qiwe-code/qiwe-code-packages", True
            )
            self.assertTrue(file.name.endswith(".qiwe-language.unsigned"))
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
                    "qiwe-code/qiwe-code-packages",
                    True,
                )
            self.assertFalse(list(output.iterdir()))

    def test_portable_packages_only_offer_platforms_supported_by_their_dependencies(self):
        with tempfile.TemporaryDirectory() as tmp, patch("package.subprocess.run"):
            output = Path(tmp)
            targets = ["linux-x86_64", "macos-aarch64"]
            for package in ("styled-components", "emotion", "react-native", "python"):
                archive = pack(package, output, targets, output, output, "org/packages", False)
                record = json.loads(next(output.glob(f"{package}-v*.catalog.json")).read_bytes())
                self.assertEqual(record["platforms"], ["all"] if package == "python" else targets)
                with tarfile.open(archive) as bundle:
                    self.assertEqual(json.load(bundle.extractfile("manifest.json"))["entry"], {})
