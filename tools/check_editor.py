"""Run the published QIWE Code client against the official fixtures and installed tools."""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def editor_binary(editor):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"],
        cwd=editor, text=True,
    ))
    names = {
        target["name"] for package in metadata["packages"]
        for target in package["targets"] if "bin" in target["kind"]
    }
    for name in ("qiwe", "iwe"):
        if name in names:
            return name
    raise ValueError("The checkout has no QIWE Code editor binary")


def check(group, editor, projects, adapter):
    with tempfile.TemporaryDirectory(prefix="qiwe-editor-profiles-") as temporary:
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
        print(f"Checking {total} official scenarios through QIWE Code ({group})", flush=True)
        tests = ["official_language_pack_scenarios"]
        if group == "node22":
            tests.extend(
                [
                    "definition_shortcut_opens_component_from_vue_template",
                    "mobile_style_rename_and_unsaved_theme_definition",
                    "css_module_rename_preview_updates_both_files_and_undoes_the_group",
                    "css_tab_enter_and_autosave_work_with_the_pack_disabled_before_requesting_format",
                    "sass_and_stylus_report_syntax_errors_clear_them_and_format_drafts",
                    "typescript_pack_uses_unsaved_siblings_for_diagnostics_and_references",
                    "typescript_follows_declaration_maps_when_the_package_ships_the_source",
                    "typescript_actions_keep_edits_and_targets_in_the_owning_project",
                    "tailwind_versions_and_css_completions_share_only_the_active_project",
                    "react_prop_rename_edits_typed_and_javascript_callers_without_touching_unrelated_fields",
                    "stylelint_file_fixes_use_the_nearest_configuration_and_undo_in_one_step",
                    "eslint_file_fixes_use_the_nearest_configuration_and_keep_unfixable_problems",
                    "missing_server_and_restarted_service_use_the_same_unsaved_snapshot",
                ]
            )
        env = os.environ.copy()
        for prefix in ("QIWE", "IWE"):
            env[f"{prefix}_LANGUAGE_PACK_FIXTURES"] = str(projects.resolve(strict=True))
            env[f"{prefix}_LANGUAGE_PACK_SOURCES"] = str(sources)
            env[f"{prefix}_LANGUAGE_ADAPTER"] = str(adapter.resolve(strict=True))
        target = editor_binary(editor)
        available = subprocess.check_output(
            ["cargo", "test", "--locked", "--bin", target, "--", "--ignored", "--list"],
            cwd=editor, env=env, text=True,
        )
        listed = {
            line.removesuffix(": test").rsplit("::", 1)[-1]
            for line in available.splitlines() if line.endswith(": test")
        }
        missing = sorted(set(tests) - listed)
        if missing:
            raise ValueError(f"The selected editor checkout lacks these scenario tests: {', '.join(missing)}")
        subprocess.run(
            [
                "cargo",
                "test",
                "--locked",
                "--bin",
                target,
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
    checkout = ROOT / ".build/qiwe"
    legacy_checkout = ROOT / ".build/iwe"
    if not checkout.is_dir() and legacy_checkout.is_dir():
        checkout = legacy_checkout
    parser.add_argument("--editor", type=Path, default=checkout)
    parser.add_argument("--projects", type=Path)
    executable = "iwe-framework-navigation" + (".exe" if os.name == "nt" else "")
    parser.add_argument(
        "--adapter", type=Path, default=ROOT / "target/release" / executable
    )
    args = parser.parse_args()
    projects = args.projects or Path(os.environ["RUNNER_TEMP"]) / "iwe-projects"
    check(args.group, args.editor, projects, args.adapter)
