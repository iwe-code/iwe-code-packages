"""Run the published IWE client against the official fixtures and installed tools."""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def check(group, editor, projects, adapter):
    with tempfile.TemporaryDirectory(prefix="iwe-editor-profiles-") as temporary:
        sources = Path(temporary)
        shutil.copytree(ROOT / "packages", sources / "packages")
        (sources / "tests").mkdir()
        total = 0
        for name in ("scenarios.json", "analysis.json"):
            cases = json.loads((ROOT / "tests" / name).read_text(encoding="utf-8"))
            selected = [
                case
                for case in cases
                if (case["project"] == "angular") == (group == "angular")
            ]
            (sources / "tests" / name).write_text(
                json.dumps(selected), encoding="utf-8"
            )
            total += len(selected)
        if not total:
            raise ValueError(f"No scenarios for {group}")
        print(f"Checking {total} official scenarios through IWE ({group})", flush=True)
        tests = ["official_language_pack_scenarios"]
        if group == "node22":
            tests.extend(
                [
                    "definition_shortcut_opens_component_from_vue_template",
                    "typescript_pack_uses_unsaved_siblings_for_diagnostics_and_references",
                ]
            )
        env = {
            **os.environ,
            "IWE_LANGUAGE_PACK_FIXTURES": str(projects.resolve(strict=True)),
            "IWE_LANGUAGE_PACK_SOURCES": str(sources),
            "IWE_LANGUAGE_ADAPTER": str(adapter.resolve(strict=True)),
        }
        subprocess.run(
            [
                "cargo",
                "test",
                "--locked",
                "--bin",
                "iwe",
                "--",
                "--ignored",
                "--nocapture",
                *tests,
            ],
            cwd=editor,
            env=env,
            check=True,
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("group", choices=("node22", "angular"))
    parser.add_argument("--editor", type=Path, default=ROOT / ".build/iwe")
    parser.add_argument("--projects", type=Path)
    executable = "iwe-framework-navigation" + (".exe" if os.name == "nt" else "")
    parser.add_argument(
        "--adapter", type=Path, default=ROOT / "target/release" / executable
    )
    args = parser.parse_args()
    projects = args.projects or Path(os.environ["RUNNER_TEMP"]) / "iwe-projects"
    check(args.group, args.editor, projects, args.adapter)
