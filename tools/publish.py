"""Publish independently versioned packages and safely resume interrupted releases."""

import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import urlparse


def digest(path):
    return "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()


class Releases:
    def __init__(self, repository):
        self.repository = repository

    def gh(self, *args):
        return subprocess.check_output(["gh", *args], text=True)

    def list(self):
        pages = self.gh(
            "api", "--paginate", "--slurp",
            f"repos/{self.repository}/releases?per_page=100",
        )
        return {item["tag_name"]: item for page in json.loads(pages) for item in page}

    def create(self, tag, record, revision, directory):
        notes = directory / "release-notes.md"
        notes.write_text(record["description"]["en"] + "\n", encoding="utf8")
        self.gh(
            "release", "create", tag, "--repo", self.repository, "--draft",
            "--target", revision, "--title", f"{record['name']['en']} {record['version']}",
            "--notes-file", str(notes),
        )

    def upload(self, tag, path):
        self.gh("release", "upload", tag, str(path), "--repo", self.repository)

    def read_record(self, tag, name, directory):
        self.gh(
            "release", "download", tag, "--pattern", name,
            "--dir", str(directory), "--repo", self.repository,
        )
        return json.loads((directory / name).read_text(encoding="utf8"))

    def finish(self, tag):
        self.gh("release", "edit", tag, "--draft=false", "--repo", self.repository)


def publish(directory, revision, remote):
    records = sorted(directory.glob("*.catalog.json"))
    if not records:
        raise ValueError("No release records to publish")
    existing = remote.list()
    for path in records:
        record = json.loads(path.read_text(encoding="utf8"))
        tag = f"{record['id']}-v{record['version']}"
        if path.name != f"{tag}.catalog.json":
            raise ValueError(f"Unexpected record filename: {path.name}")
        asset = directory / Path(urlparse(record["url"]).path).name
        checksum = "sha256:" + record["sha256"]
        if digest(asset) != checksum:
            raise ValueError(f"Local release asset differs from {path.name}")
        release = existing.get(tag)
        with tempfile.TemporaryDirectory() as temporary:
            scratch = Path(temporary)
            if release:
                assets = {item["name"]: item["digest"] for item in release["assets"]}
                if not release["draft"]:
                    # Migrated tags retain their original record and a record for the renamed assets.
                    migrated_record = f"{tag}.qiwe.catalog.json"
                    record_name = migrated_record if migrated_record in assets else path.name
                    previous = remote.read_record(tag, record_name, scratch)
                    previous_checksum = "sha256:" + previous["sha256"]
                    if (
                        assets.get(asset.name) != previous_checksum
                        or dict(previous, sha256=record["sha256"]) != record
                    ):
                        raise ValueError(f"Published release conflicts with {tag}")
                    print(f"Already published {tag}")
                    continue
                if release["target_commitish"] != revision:
                    raise ValueError(f"Resume {tag} from its original workflow run")
            else:
                assets = {}
                remote.create(tag, record, revision, scratch)
            for file, expected in ((asset, checksum), (path, digest(path))):
                if file.name in assets:
                    if assets[file.name] != expected:
                        raise ValueError(f"Existing draft asset differs: {tag}/{file.name}")
                else:
                    remote.upload(tag, file)
            remote.finish(tag)
            print(f"Published {tag}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--revision", required=True)
    args = parser.parse_args()
    publish(args.directory, args.revision, Releases(args.repository))
