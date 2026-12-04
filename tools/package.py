"""Build one versioned release asset and its catalog record."""

import argparse
import gzip
import hashlib
import io
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = (
    "linux-x86",
    "linux-x86_64",
    "linux-aarch64",
    "macos-x86_64",
    "macos-aarch64",
    "windows-x86",
    "windows-x86_64",
)


def add(archive, name, content):
    member = tarfile.TarInfo(name)
    member.size = len(content)
    member.mode = 0o644
    archive.addfile(member, io.BytesIO(content))


def uses_adapter(profile):
    return any(
        not route["server"].get("program")
        or route["server"].get("settings", {}).get("qiwe", {}).get("projectModel")
        for route in profile["routes"]
    )


def has_native_dependency(dependencies):
    pending = list(dependencies)
    visited = set()
    while pending:
        identifier = pending.pop()
        if identifier in visited:
            continue
        visited.add(identifier)
        package = ROOT / "packages" / identifier
        release = json.loads((package / "release.json").read_bytes())
        if release["kind"] == "module" or (
            release["kind"] == "language" and uses_adapter(json.loads((package / "language.json").read_bytes()))
        ):
            return True
        pending.extend(release["dependencies"])
    return False


def pack(package_id, binaries, targets, signer, output, repository, unsigned):
    package_id = {"qiwe-counter": "iwe-counter", "qiwe-tide": "iwe-tide"}.get(package_id, package_id)
    if package_id not in {p.name for p in (ROOT / "packages").iterdir() if p.is_dir()}:
        raise ValueError("Unknown package")
    package = ROOT / "packages" / package_id
    release = json.loads((package / "release.json").read_text(encoding="utf8"))
    if release["id"] != package_id:
        raise ValueError("Package ID mismatch")
    version = release["version"]
    kind = release["kind"]
    tag = f"{package_id}-v{version}"
    output.mkdir(parents=True, exist_ok=True)
    ext = {"language": "qiwe-language", "module": "qiwe-module", "theme": "json"}[kind]
    public_name = {"iwe-counter": "qiwe-counter", "iwe-tide": "qiwe-tide"}.get(package_id, package_id)
    file = output / f"{public_name}-{version}.{ext}"
    platforms = ["all"]
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        staged = Path(tmp) / file.name
        if kind == "theme":
            source = package / "theme.json"
            theme = json.loads(source.read_text(encoding="utf8"))
            if theme["id"] != package_id or theme["version"] != 1:
                raise ValueError("Invalid theme identity")
            shutil.copyfile(source, staged)
        else:
            entry = {}
            payload = {}
            manifest = {
                "id": package_id,
                "version": version,
                "minAppVersion": release["minAppVersion"],
            }
            binary = None
            if kind == "language":
                profile = (package / "language.json").read_bytes()
                descriptor = json.loads(profile)
                if descriptor["id"] != package_id or descriptor["version"] != version:
                    raise ValueError("Descriptor identity mismatch")
                payload["assets/language.json"] = profile
                if uses_adapter(descriptor):
                    binary = "iwe-framework-navigation"
            else:
                manifest.update(
                    api=1,
                    placement="bottom",
                    permissions=[],
                    name=release["name"],
                    description=release["description"],
                )
                binary = "iwe-counter"
            if binary or has_native_dependency(release["dependencies"]):
                if not targets:
                    raise ValueError("Specify targets for this package and its native dependencies")
                platforms = sorted(set(targets))
                if not set(platforms).issubset(TARGETS):
                    raise ValueError("Unknown target")
            if binary:
                for target in platforms:
                    exe = binary + (".exe" if target.startswith("windows-") else "")
                    payload[f"binaries/{target}/{exe}"] = (
                        binaries / target / exe
                    ).read_bytes()
                    entry[target] = exe
            manifest["entry"] = entry
            manifest["digests"] = {
                name: hashlib.sha256(content).hexdigest()
                for name, content in payload.items()
            }
            with (
                staged.open("wb") as stream,
                gzip.GzipFile(
                    fileobj=stream, mode="wb", filename="", mtime=0
                ) as zipped,
                tarfile.open(
                    mode="w", fileobj=zipped, format=tarfile.USTAR_FORMAT
                ) as archive,
            ):
                add(
                    archive,
                    "manifest.json",
                    json.dumps(manifest, separators=(",", ":")).encode(),
                )
                for name, content in sorted(payload.items()):
                    add(archive, name, content)
            if unsigned:
                file = file.with_suffix(file.suffix + ".unsigned")
            else:
                if signer is None:
                    raise ValueError(
                        "Provide the QIWE Code checkout with --qiwe to sign modules"
                    )
                env = os.environ.copy()
                if env.get("QIWE_MODULE_SIGNING_KEY"):
                    # Published signers through v1.6.8 read the original variable.
                    env["IWE_MODULE_SIGNING_KEY"] = env["QIWE_MODULE_SIGNING_KEY"]
                subprocess.run(
                    [
                        sys.executable,
                        str(signer / ".github/scripts/sign-module.py"),
                        str(staged),
                    ],
                    check=True,
                    env=env,
                )
        staged.replace(file)
    if not unsigned or kind == "theme":
        record = dict(
            release,
            platforms=platforms,
            source=f"https://github.com/{repository}",
            url=f"https://github.com/{repository}/releases/download/{tag}/{file.name}",
            sha256=hashlib.sha256(file.read_bytes()).hexdigest(),
        )
        (output / f"{tag}.catalog.json").write_text(
            json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf8"
        )
    return file


def package_selection(selection):
    if selection != "all-signed":
        return [selection]
    return sorted(
        path.parent.name for path in (ROOT / "packages").glob("*/release.json")
        if json.loads(path.read_bytes())["kind"] in ("language", "module")
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package")
    parser.add_argument("--binary-dir", type=Path, default=ROOT / ".build")
    parser.add_argument("--target", choices=TARGETS, action="append")
    parser.add_argument("--qiwe", "--iwe", dest="editor", type=Path, help="Reviewed editor checkout containing the module signer")
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    parser.add_argument("--repository", default="qiwe-code/qiwe-code-packages")
    parser.add_argument(
        "--unsigned",
        action="store_true",
        help="Create a local development archive without a release record",
    )
    args = parser.parse_args()
    for package in package_selection(args.package):
        file = pack(
            package,
            args.binary_dir,
            args.target,
            args.editor,
            args.output,
            args.repository,
            args.unsigned,
        )
        print(file)


if __name__ == "__main__":
    main()
