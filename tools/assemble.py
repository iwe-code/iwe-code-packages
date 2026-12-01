"""Collect the two native executables from a Rust target directory."""

import argparse
import shutil
from pathlib import Path

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("target")
    p.add_argument("source", type=Path)
    args = p.parse_args()
    out = Path(".build") / args.target
    out.mkdir(parents=True, exist_ok=True)
    for stem in ("iwe-counter", "iwe-framework-navigation"):
        name = stem + (".exe" if args.target.startswith("windows-") else "")
        shutil.copyfile(args.source / name, out / name)
