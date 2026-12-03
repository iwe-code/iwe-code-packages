"""Prepare isolated comparison projects for the QIWE editor service."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def prepare(destination):
    spec = json.loads((ROOT / "tests/ecosystem.json").read_text())
    destination.mkdir()
    destination = destination.resolve()
    tools = destination / "tools"
    tools.mkdir()
    (tools / "package.json").write_text(json.dumps({"private": True, "dependencies": spec["tools"]}))
    npm = shutil.which("npm") or "npm"
    subprocess.run([npm, "install", "--ignore-scripts", "--legacy-peer-deps", "--no-audit", "--no-fund"], cwd=tools, check=True)
    modules = tools / "node_modules"
    shutil.copytree(ROOT / "packages", destination / "packages")
    tests = destination / "tests"
    tests.mkdir()
    (tests / "scenarios.json").write_text(json.dumps(spec["operations"], indent=2))
    (tests / "analysis.json").write_text("[]")
    for name, sample in spec["projects"].items():
        directory = destination / "projects" / name
        directory.mkdir(parents=True)
        dependencies = {key: spec["tools"][key] for key in sample["dependencies"]}
        (directory / "package.json").write_text(json.dumps({"name": f"qiwe-{name}", "private": True, "dependencies": dependencies}))
        config = {"compilerOptions": {"strict": True, "skipLibCheck": True, "target": "ES2022",
                  "module": "ESNext", "moduleResolution": "Bundler", "jsx": "react-jsx",
                  **sample["compilerOptions"]}, "include": ["**/*"]}
        if "cmkOptions" in sample:
            config["cmkOptions"] = sample["cmkOptions"]
        (directory / "tsconfig.json").write_text(json.dumps(config))
        for filename, content in sample["files"].items():
            (directory / filename).write_text(content)
        if os.name == "nt":
            subprocess.run(["cmd.exe", "/d", "/c", "mklink", "/J", str(directory / "node_modules"), str(modules)], check=True)
        else:
            (directory / "node_modules").symlink_to(modules, target_is_directory=True)
    panda = modules / ".bin" / ("panda.cmd" if os.name == "nt" else "panda")
    subprocess.run([str(panda), "codegen"], cwd=destination / "projects/panda", check=True)
    print(f"Prepared {len(spec['projects'])} projects and {len(spec['operations'])} editor operations in {destination}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="An unused path for the comparison workspace")
    prepare(parser.parse_args().destination)
