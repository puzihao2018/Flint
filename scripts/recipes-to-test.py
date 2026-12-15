#!/usr/bin/env python3
"""Print which data recipes CI should test, as `recipes=<JSON list>`, and the
smoke-test matrix as `matrix=<JSON>`: one runner per recipe and platform it
lists under `support` in its catalog entry.

On a pull request, only the recipes it touches (registry/<id>.*,
registry/<id>-*.lock, scripts/smoke/<id>.*), or every recipe when it changes
something they share (the engine's recipe code, the CLI's recipe tools, the
workflow). On a schedule or by hand, every recipe.

    python3 scripts/recipes-to-test.py [--base <git ref>]
"""
import argparse
import json
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
SHARED = (
    "crates/flint-core/src/engine/recipes/",
    "crates/flint-core/src/engine/catalog",
    "crates/flint-core/build.rs",
    "crates/flint-cli/src/recipe.rs",
    "registry/node.json",
    ".github/workflows/recipes.yml",
    "scripts/recipes-to-test.py",
)


def every() -> list[str]:
    return sorted(p.name[: -len(".recipe.yaml")] for p in (ROOT / "registry").glob("*.recipe.yaml"))


def touched(base: str, ids: list[str]) -> list[str]:
    changed = subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"],
        capture_output=True, text=True, check=True, cwd=ROOT,
    ).stdout.split()
    if any(f.startswith(SHARED) for f in changed):
        return ids
    picked = set()
    for f in changed:
        name = pathlib.PurePosixPath(f).name
        folder = str(pathlib.PurePosixPath(f).parent)
        if folder not in ("registry", "scripts/smoke"):
            continue
        for i in ids:
            # <id>.recipe.yaml, <id>.json, <id>-<version>-*.lock, <id>.py, <id>.setup.sh
            if re.match(rf"^{re.escape(i)}(\.|-\d)", name):
                picked.add(i)
    return sorted(picked)


RUNNERS = {"macos-arm64": "macos-15", "linux-x64": "ubuntu-24.04", "windows-x64": "windows-2025"}


def variant_platforms(recipe_id: str) -> list[tuple[str, str]]:
    """(variant, platform) for each build with its own lock
    (environment.variantIndexes), read without a YAML library."""
    text = (ROOT / "registry" / f"{recipe_id}.recipe.yaml").read_text()
    found, variant, inside = [], None, False
    for line in text.splitlines():
        if line.strip().startswith("#") or not line.strip():
            continue
        indent = len(line) - len(line.lstrip())
        if line.strip() == "variantIndexes:":
            inside, base = True, indent
            continue
        if inside and indent <= base:
            inside = False
        if inside and line.rstrip().endswith(":"):
            key = line.strip()[:-1]
            if indent == base + 2:
                variant = key
            elif variant:
                found.append((variant, key))
        elif inside and indent == base + 4 and ":" in line and variant:
            found.append((variant, line.strip().split(":")[0]))
    return found


def matrix(ids: list[str]) -> dict:
    include = []
    for i in ids:
        catalog = json.loads((ROOT / "registry" / f"{i}.json").read_text())
        support = catalog["support"]
        # Where the runner cannot use the build Flint would pick (no Metal
        # device for PyTorch on macOS VMs), the smoke test runs another.
        pick = catalog.get("smokeVariant", {})
        include += [
            {"os": RUNNERS[p], "recipe": i, "variant": "", "pick": pick.get(p, "")}
            for p in RUNNERS
            if p in support
        ]
        # Builds a runner cannot run (CUDA without a GPU) are installed and checked.
        include += [
            {"os": RUNNERS[p], "recipe": i, "variant": v, "pick": ""}
            for v, p in variant_platforms(i)
            if p in RUNNERS
        ]
    return {"include": include}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", help="the pull request's base commit; omit to test every recipe")
    args = ap.parse_args()
    ids = every()
    picked = touched(args.base, ids) if args.base else ids
    print("recipes=" + json.dumps(picked))
    print("matrix=" + json.dumps(matrix(picked)))


if __name__ == "__main__":
    main()
