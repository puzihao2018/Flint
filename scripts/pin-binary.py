#!/usr/bin/env python3
"""Pin the archives of a binary recipe (environment.kind: binary).

For each release in registry/<id>.json, find the GitHub release named by the
recipe's `tag`, match the recipe's `assets` patterns (fnmatch, `${tag}` and
`${version}` expanded) against its asset names, and record name, URL, size
and SHA-256 under the release's `artifacts`. The SHA-256 comes from GitHub's
asset digest, or from hashing the download when GitHub has none.

  scripts/pin-binary.py llama-cpp            # print what would change
  scripts/pin-binary.py llama-cpp --write    # update registry/llama-cpp.json
  scripts/pin-binary.py llama-cpp --check    # fail if the pins are stale
  scripts/pin-binary.py llama-cpp --latest --write   # add the newest release

--recipe PATH reads the recipe from elsewhere (e.g. a draft). Set
GITHUB_TOKEN to avoid API rate limits. Needs PyYAML.
"""
import argparse
import fnmatch
import hashlib
import json
import os
import sys
import urllib.request
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent


def api(path):
    request = urllib.request.Request(
        f"https://api.github.com/{path}",
        headers={"Accept": "application/vnd.github+json", "User-Agent": "flint-pin"},
    )
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)


def sha256_of(url):
    digest = hashlib.sha256()
    request = urllib.request.Request(url, headers={"User-Agent": "flint-pin"})
    with urllib.request.urlopen(request, timeout=600) as response:
        while chunk := response.read(1 << 20):
            digest.update(chunk)
    return digest.hexdigest()


def version_of(tag_pattern, tag):
    prefix, _, suffix = tag_pattern.partition("${version}")
    if not (tag.startswith(prefix) and tag.endswith(suffix)):
        sys.exit(f"tag {tag} does not fit pattern {tag_pattern}")
    return tag[len(prefix) : len(tag) - len(suffix) if suffix else None]


def fetch_text(url):
    request = urllib.request.Request(url, headers={"User-Agent": "flint-pin"})
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read().decode().strip()


def pin(env, version):
    tag = env["tag"].replace("${version}", version)
    release = api(f"repos/{env['github']}/releases/tags/{tag}")
    pointer = env.get("assetsTagFile")
    if pointer:
        # This release names another one (e.g. a nightly build) that carries
        # the archives; ${tag} in the patterns is that one's tag.
        [file] = [a for a in release["assets"] if a["name"] == pointer]
        tag = fetch_text(file["browser_download_url"])
        print(f"{env['tag'].replace('${version}', version)}: archives come from {tag}", file=sys.stderr)
        release = api(f"repos/{env['github']}/releases/tags/{tag}")
    assets = {a["name"]: a for a in release["assets"]}
    pinned = {}
    for platform, variants in env["assets"].items():
        for variant, patterns in variants.items():
            files = []
            for pattern in patterns:
                pattern = pattern.replace("${tag}", tag).replace("${version}", version)
                names = sorted(n for n in assets if fnmatch.fnmatchcase(n, pattern))
                if len(names) != 1:
                    print(f"assets of {tag}:", *sorted(assets), sep="\n  ", file=sys.stderr)
                    sys.exit(f"{platform}/{variant}: {pattern!r} matches {names or 'nothing'}")
                a = assets[names[0]]
                digest = (a.get("digest") or "").removeprefix("sha256:")
                if len(digest) != 64:
                    digest = sha256_of(a["browser_download_url"])
                files.append(
                    {
                        "name": a["name"],
                        "url": a["browser_download_url"],
                        "sha256": digest,
                        "size": a["size"],
                    }
                )
            pinned.setdefault(platform, {})[variant] = files
    return tag, release, pinned, (tag if pointer else None)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("id")
    parser.add_argument("--recipe")
    parser.add_argument("--catalog")
    parser.add_argument("--latest", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()

    recipe = yaml.safe_load(
        Path(args.recipe or ROOT / "registry" / f"{args.id}.recipe.yaml").read_text()
    )
    env = recipe["environment"]
    if env.get("kind") != "binary":
        sys.exit(f"{args.id} is not a binary recipe")
    catalog_path = Path(args.catalog or ROOT / "registry" / f"{args.id}.json")
    catalog = json.loads(catalog_path.read_text())
    releases = catalog.setdefault("releases", [])

    if args.latest:
        latest = api(f"repos/{env['github']}/releases/latest")
        print(f"latest release: {latest['tag_name']}", file=sys.stderr)
        print(*sorted(a["name"] for a in latest["assets"]), sep="\n  ", file=sys.stderr)
        version = version_of(env["tag"], latest["tag_name"])
        if not any(r["version"] == version for r in releases):
            releases.append(
                {
                    "version": version,
                    "label": version,
                    "releaseUrl": latest["html_url"],
                    "notes": "",
                }
            )
    stale = []
    for r in releases:
        tag, release, pinned, build = pin(env, r["version"])
        print(f"{tag}: published {release.get('published_at')}", file=sys.stderr)
        if r.get("artifacts") != pinned or r.get("buildTag") != build:
            stale.append(r["version"])
            r["artifacts"] = pinned
            if build:
                r["buildTag"] = build
    text = json.dumps(catalog, ensure_ascii=False, indent=2) + "\n"
    if args.check:
        if stale:
            print("-----BEGIN registry/%s.json-----" % args.id)
            print(text, end="")
            print("-----END registry/%s.json-----" % args.id)
            sys.exit(f"stale pins for {', '.join(stale)}")
        print(f"{args.id}: pins are current")
    elif args.write:
        catalog_path.write_text(text)
        print(f"wrote {catalog_path}")
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
