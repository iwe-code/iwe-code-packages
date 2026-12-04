"""Prepare isolated fixture projects for real language servers."""

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def prepare(target, modules, composer):
    projects = ROOT / "tests/projects"
    shutil.copytree(
        projects, target,
        ignore=lambda path, names: {"target"} if Path(path) in (projects / "rust", projects / "cargo-traits") else set(),
    )
    for name in ("css-modules", "postcss", "stylelint", "eslint", "astro", "vue", "nuxt", "svelte", "sveltekit", "angular", "typescript", "react", "next", "react-native", "react-native-unistyles", "expo", "emotion", "styled-components"):
        (target / name / "node_modules").symlink_to(
            modules.resolve(), target_is_directory=True
        )
    for project, package in (("tailwind-v3", "tailwindcss-v3"), ("tailwind-v4", "tailwindcss")):
        local = target / project / "node_modules"
        local.mkdir()
        (local / "tailwindcss").symlink_to(modules.resolve() / package, target_is_directory=True)
    conditions = target / "node-conditions"
    shutil.copytree(conditions / "packages/dual", conditions / "node_modules/dual")
    subprocess.run([shutil.which(composer) or composer, "dump-autoload", "--no-plugins", "--no-scripts"],
                   cwd=target / "php-types", check=True)
    env = target / "python/.venv"
    subprocess.run(
        [sys.executable, "-m", "venv", "--without-pip", str(env)], check=True
    )
    python = env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    site = subprocess.check_output(
        [str(python), "-c", "import sysconfig;print(sysconfig.get_path('purelib'))"],
        text=True,
    ).strip()
    folder = Path(site) / "iwe_fixture_dependency"
    folder.mkdir()
    (folder / "__init__.py").write_text(
        'def title() -> str:\n    return "Ada"\n', encoding="utf8"
    )
    for project in ("php", "psalm"):
        subprocess.run(
            [
                shutil.which(composer) or composer,
                "install",
                "--no-interaction",
                "--no-plugins",
                "--no-scripts",
                "--quiet",
            ],
            cwd=target / project,
            check=True,
        )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("target", type=Path)
    p.add_argument("--node-modules", type=Path, required=True)
    p.add_argument("--composer", default="composer")
    args = p.parse_args()
    prepare(args.target, args.node_modules, args.composer)
