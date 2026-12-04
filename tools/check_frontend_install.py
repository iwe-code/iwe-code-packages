"""Build test-signed language packages and install them through the QIWE store."""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from check_editor import editor_binary
from package import ROOT, TARGETS

FRONTEND_PACKAGES = (
    "typescript", "react", "next", "vue", "nuxt", "angular", "svelte", "sveltekit",
    "astro", "css", "scss", "less", "sass", "stylus", "postcss", "css-modules",
    "react-native", "react-native-unistyles", "styled-components", "emotion",
    "tailwind", "stylelint", "eslint",
)


def check(editor, target, packages=FRONTEND_PACKAGES, profile=None):
    editor = editor.resolve(strict=True)
    install_env = {}
    if profile is not None:
        profile = profile.resolve()
        profile.mkdir(parents=True, exist_ok=False)
        install_env["IWE_TEST_INSTALL_PROFILE"] = str(profile)
    with tempfile.TemporaryDirectory(prefix="qiwe-frontend-install-") as temporary:
        workspace = Path(temporary)
        signer = workspace / "signer"
        script = signer / ".github/scripts/sign-module.py"
        script.parent.mkdir(parents=True)
        shutil.copy2(editor / ".github/scripts/sign-module.py", script)
        (signer / "assets").mkdir()

        private_key = subprocess.check_output(["openssl", "genpkey", "-algorithm", "ed25519"])
        public_der = subprocess.check_output(
            ["openssl", "pkey", "-pubout", "-outform", "der"], input=private_key,
        )
        # Ed25519 SubjectPublicKeyInfo contains a 32-byte public key.
        if len(public_der) != 44 or not public_der.startswith(bytes.fromhex("302a300506032b6570032100")):
            raise ValueError("OpenSSL returned an unexpected public key format")
        public_key = public_der[-32:]
        (signer / "assets/module-release-public-key.bin").write_bytes(public_key)
        assets = workspace / "assets"
        assets.mkdir()
        (assets / "test-public-key.bin").write_bytes(public_key)

        build = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
        if not build.is_absolute():
            build = ROOT / build
        subprocess.run(
            ["cargo", "build", "--locked", "--release", "--target-dir", build,
             "-p", "iwe-framework-navigation"], cwd=ROOT, check=True,
        )
        name = "iwe-framework-navigation" + (".exe" if os.name == "nt" else "")
        binaries = workspace / "binaries"
        (binaries / target).mkdir(parents=True)
        cargo_target = os.environ.get("CARGO_BUILD_TARGET", "")
        shutil.copy2(build / cargo_target / "release" / name, binaries / target / name)
        signing_env = dict(os.environ, QIWE_MODULE_SIGNING_KEY=private_key.decode("ascii"))
        for package in packages:
            subprocess.run(
                [sys.executable, ROOT / "tools/package.py", package, "--target", target,
                 "--binary-dir", binaries, "--qiwe", signer, "--output", assets],
                check=True, env=signing_env,
            )
        test = "signed_frontend_pack_installation_activation_disable_and_restart"
        target_name = editor_binary(editor)
        command = ["cargo", "test", "--locked", "--bin", target_name, test]
        available = subprocess.check_output(command + ["--", "--ignored", "--list"], cwd=editor, text=True)
        if f"::{test}: test" not in available:
            raise ValueError("The selected editor lacks the frontend store verification")
        subprocess.run(
            command + ["--", "--ignored", "--nocapture"], cwd=editor, check=True,
            env=dict(os.environ, IWE_TEST_SIGNED_PACKS=str(assets), **install_env),
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", required=True, type=Path)
    parser.add_argument("--target", required=True, choices=TARGETS, help="The current host package target")
    parser.add_argument("--profile", type=Path, help="Create a new test profile with the verified packages")
    parser.add_argument("--packages", nargs="+", default=FRONTEND_PACKAGES,
                        choices=sorted(p.parent.name for p in (ROOT / "packages").glob("*/language.json")),
                        help="Language packages to install together. Include their language dependencies.")
    args = parser.parse_args()
    check(args.editor, args.target, args.packages, args.profile)
