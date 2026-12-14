#!/usr/bin/env python3
"""Build the online catalog index from registry/.

The index carries every data recipe (registry/<id>.recipe.yaml), its catalog
entry (registry/<id>.json) and its locks (registry/<id>-<version>-*.lock),
selected exactly as crates/flint-core/build.rs embeds them. Flint reads it in
crates/flint-core/src/engine/catalog.rs. CI signs the output with the release
key (`tauri signer sign`) and publishes both files on GitHub Pages.

Usage: build-catalog-index.py OUT [--serial N] [--min-flint VERSION]
       [--registry DIR] [--only ID ...]
"""
import argparse
import json
import pathlib
import subprocess
import sys

FORMAT = 1


def serial_from_git() -> int:
    """Commit time of HEAD: grows with every publication from main."""
    out = subprocess.run(
        ["git", "log", "-1", "--format=%ct"], capture_output=True, text=True, check=True
    )
    return int(out.stdout.strip())


def build(registry: pathlib.Path, only: list[str]) -> list[dict]:
    names = sorted(p.name for p in registry.iterdir())
    packages = []
    for name in names:
        if not name.endswith(".recipe.yaml"):
            continue
        pid = name[: -len(".recipe.yaml")]
        if only and pid not in only:
            continue
        catalog = json.loads((registry / f"{pid}.json").read_text(encoding="utf-8"))
        if catalog.get("id") != pid:
            sys.exit(f"registry/{pid}.json: id must be {pid!r}")
        locks = {
            n: (registry / n).read_text(encoding="utf-8")
            for n in names
            if n.endswith(".lock")
            and n.startswith(f"{pid}-")
            and n[len(pid) + 1 : len(pid) + 2].isdigit()
        }
        packages.append(
            {
                "id": pid,
                "recipe": (registry / name).read_text(encoding="utf-8"),
                "catalog": catalog,
                "locks": locks,
            }
        )
    return packages


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("out", type=pathlib.Path)
    ap.add_argument("--serial", type=int)
    ap.add_argument("--min-flint")
    ap.add_argument(
        "--registry",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent.parent / "registry",
    )
    ap.add_argument("--only", nargs="*", default=[])
    args = ap.parse_args()
    index = {
        "format": FORMAT,
        "serial": args.serial if args.serial is not None else serial_from_git(),
        "packages": build(args.registry, args.only),
    }
    if args.min_flint:
        index["minFlint"] = args.min_flint
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(index, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
    )
    size = args.out.stat().st_size
    print(
        f"{args.out}: serial {index['serial']}, {len(index['packages'])} packages, "
        f"{size / 1e6:.2f} MB"
    )


if __name__ == "__main__":
    main()
