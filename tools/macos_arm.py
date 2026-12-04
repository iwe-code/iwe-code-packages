"""Collect cross-compiled tests and run the exact release artifacts on Apple Silicon."""

import argparse
import hashlib
import io
import json
import os
import platform
import shutil
import struct
import subprocess
import sys
import time
import zipfile
from pathlib import Path

from release_build import select_build

ROOT = Path(__file__).resolve().parents[1]
TARGET = "aarch64-apple-darwin"
BINARIES = {"iwe-counter", "iwe-framework-navigation"}


def collect(output):
    output.mkdir(parents=True, exist_ok=True)
    messages = subprocess.check_output([
        "cargo", "test", "--workspace", "--locked", "--release", "--no-run",
        "--target", TARGET, "--message-format=json",
    ], text=True)
    for line in messages.splitlines():
        item = json.loads(line)
        if item.get("executable") and item["profile"]["test"]:
            shutil.copyfile(item["executable"], output / ("test-" + item["target"]["name"]))


def extract(repository, item, output, names=None):
    endpoint = f"repos/{repository}/actions/artifacts/{item['id']}/zip"
    for attempt in range(3):
        result = subprocess.run(["gh", "api", endpoint], capture_output=True, check=False)
        if result.returncode == 0:
            break
        time.sleep(attempt + 1)
    if result.returncode or "sha256:" + hashlib.sha256(result.stdout).hexdigest() != item["digest"]:
        raise ValueError(f"Failed to download or verify {item['name']}")
    output.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BytesIO(result.stdout)) as archive:
        members = archive.namelist()
        if not members or len(set(members)) != len(members):
            raise ValueError("Missing or duplicate native binaries")
        if names and set(members) != names:
            raise ValueError("Unexpected set of release binaries")
        files = []
        for name in members:
            if Path(name).name != name or (not names and not name.startswith("test-")):
                raise ValueError("Unexpected native artifact path")
            binary = archive.read(name)
            if binary[:8] != struct.pack("<II", 0xfeedfacf, 0x0100000c):
                raise ValueError(f"{name} is not a 64-bit arm64 Mach-O")
            target = output / name
            target.write_bytes(binary)
            target.chmod(0o755)
            files.append(target)
        return files


def verify(repository, revision, run_id):
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        raise ValueError("Run the native checks on a Mac with an Apple Silicon processor")
    run, artifacts = select_build(repository, revision, run_id)
    output = ROOT / ".build" / f"ci-{run}"
    binaries = output / "macos-aarch64"
    extract(repository, artifacts["macos-aarch64"], binaries, BINARIES)
    suites = extract(repository, artifacts["macos-aarch64-tests"], output / "macos-aarch64-tests")
    env = os.environ.copy()
    for name in ("QIWE_COUNTER_TEST_BINARY", "IWE_COUNTER_TEST_BINARY"):
        env[name] = str(binaries / "iwe-counter")
    for suite in suites:
        subprocess.run([str(suite)], check=True, env=env, cwd=ROOT)
    subprocess.run([
        sys.executable, str(ROOT / "tools/probe.py"),
        "--native-only", "--adapter", str(binaries / "iwe-framework-navigation"),
        str(ROOT / "tests/projects"), "django", "laravel", "symfony", "next", "nuxt", "sveltekit", "less", "style-navigation",
    ], check=True)
    print("Verified macOS arm64 release archive:", artifacts["macos-aarch64"]["digest"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    build = commands.add_parser("collect")
    build.add_argument("output", type=Path)
    test = commands.add_parser("verify")
    test.add_argument("run_id", type=int)
    test.add_argument("--repository", default="qiwe-code/qiwe-code-packages")
    args = parser.parse_args()
    if args.command == "collect":
        collect(args.output)
    else:
        commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        verify(args.repository, commit, args.run_id)
