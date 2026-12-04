"""Resolve tested native artifacts from the official main-branch build."""

import argparse
import json
import re
import subprocess


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", path]))


def select_build(repository, revision, run_id=None):
    if not re.fullmatch(r"[a-f0-9]{40}", revision):
        raise ValueError("Provide the full source commit")
    root = f"repos/{repository}/actions"
    workflow = api(f"{root}/workflows/packages.yml")["id"]
    if run_id:
        run = api(f"{root}/runs/{int(run_id)}")
    else:
        query = f"branch=main&event=push&status=success&head_sha={revision}&per_page=1"
        runs = api(f"{root}/workflows/{workflow}/runs?{query}")["workflow_runs"]
        if not runs:
            raise ValueError("No successful official build for this commit")
        run = runs[0]
    if (
        run["workflow_id"] != workflow
        or run["head_repository"]["full_name"] != repository
        or run["repository"]["full_name"] != repository
        or run["event"] != "push"
        or run["head_branch"] != "main"
        or run["head_sha"] != revision
        or run["conclusion"] != "success"
    ):
        raise ValueError("Build provenance differs from the official push at this commit")
    artifacts = api(f"{root}/runs/{run['id']}/artifacts?per_page=100")["artifacts"]
    files = {item["name"]: item for item in artifacts if not item["expired"]}
    required = {
        "macos-aarch64", "macos-aarch64-tests", "macos-x86_64",
        "windows-x86", "windows-x86_64", "linux-x86", "linux-x86_64", "linux-aarch64",
    }
    if not required.issubset(files):
        raise ValueError("Required platform artifacts have expired or are missing")
    return run["id"], files


def check_local_digest(verified, artifact):
    if verified and (
        not re.fullmatch(r"sha256:[a-f0-9]{64}", verified)
        or verified != artifact["digest"]
    ):
        raise ValueError("The native verification digest differs from the build artifact")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository")
    parser.add_argument("revision")
    parser.add_argument("--verified-digest", default="")
    args = parser.parse_args()
    identifier, files = select_build(args.repository, args.revision)
    check_local_digest(args.verified_digest, files["macos-aarch64"])
    print(identifier)
