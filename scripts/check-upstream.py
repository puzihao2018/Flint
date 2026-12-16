#!/usr/bin/env python3
"""Check each catalog app's upstream for a release newer than Flint's newest.

Prints a Markdown summary (for the weekly "Catalog upkeep" issue) and, with
--json, the same as JSON. It never changes the registry: adding a release
stays a reviewed pull request (`flint recipe lock` + `flint recipe test`).

Where it looks, per app:
- a Python package pinned as `name==${version}` in the recipe: PyPI;
- an npm package pinned as `name@${version}`: the npm registry;
- a source archive from a GitHub tag: the GitHub repository's latest release;
- llama.cpp: its newest stable vX.Y.Z tag;
- SearXNG (no releases; Flint names a dated commit): the date of the newest
  commit on its default branch, reported once it is 30 days past ours.

Usage: python3 scripts/check-upstream.py [--json FILE] [--out FILE]
Set GITHUB_TOKEN to avoid GitHub's anonymous rate limit.
"""
import argparse
import json
import os
import re
import sys
import urllib.request
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "registry"

# Where a version comes from when the recipe doesn't say: MinerU's recipe is
# code, and llama.cpp's GitHub releases are nightly builds (bNNNN) while Flint
# names its stable vX.Y.Z tags.
# A dated-commit pin (SearXNG) counts as behind only after this many days.
ROLLING_DAYS = 30

OVERRIDES = {"mineru": ("pypi", "mineru"), "llama-cpp": ("github-tag", "ggml-org/llama.cpp")}


def get(url):
    headers = {"User-Agent": "flint-catalog-upkeep", "Accept": "application/json"}
    token = os.environ.get("GITHUB_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        headers["Authorization"] = f"Bearer {token}"
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=30) as r:
        return json.load(r)


def parse(v):
    """A sortable key: numeric parts first, pre-releases (a, b, rc, dev) below finals."""
    v = v.lstrip("v")
    m = re.match(r"^(\d+(?:\.\d+)*)(.*)$", v)
    if not m:
        return ((), 0, v)
    nums = tuple(int(x) for x in m.group(1).split("."))
    nums = nums + (0,) * (4 - len(nums))
    rest = m.group(2)
    return (nums, 0 if rest else 1, rest)


def prerelease(v):
    return bool(re.search(r"(a|b|rc|dev|alpha|beta|pre)\d*", v.lstrip("v").split("+")[0].lower()))


def source_of(app_id, recipe_text, upstream):
    if app_id in OVERRIDES:
        return OVERRIDES[app_id]
    if app_id == "searxng":
        return ("github-commit", github_repo(upstream))
    m = re.search(r'"([A-Za-z0-9_.\-\[\]]+)==\$\{version\}"', recipe_text)
    if m:
        return ("pypi", re.sub(r"\[.*\]", "", m.group(1)))
    m = re.search(r'"(@?[A-Za-z0-9_.\-/]+)@\$\{version\}"', recipe_text)
    if m:
        return ("npm", m.group(1))
    return ("github-release", github_repo(upstream))


def github_repo(url):
    m = re.match(r"https://github\.com/([^/]+/[^/#?]+)", url or "")
    return m.group(1) if m else None


def newest(kind, name, include_pre):
    if not name:
        raise RuntimeError("no upstream to check")
    if kind == "pypi":
        data = get(f"https://pypi.org/pypi/{name}/json")
        versions = [v for v, files in data["releases"].items()
                    if files and not all(f.get("yanked") for f in files)]
        return max((v for v in versions if include_pre or not prerelease(v)), key=parse), f"https://pypi.org/project/{name}/"
    if kind == "npm":
        data = get(f"https://registry.npmjs.org/{name}")
        versions = [v for v in data["versions"] if include_pre or not prerelease(v)]
        return max(versions, key=parse), f"https://www.npmjs.com/package/{name}"
    if kind == "github-release":
        # releases/latest can be a release candidate that upstream didn't flag
        # as a pre-release (Speaches v0.9.0-rc.3), so filter by tag too.
        releases = [r for r in get(f"https://api.github.com/repos/{name}/releases?per_page=30")
                    if not r["draft"] and (include_pre or not (r["prerelease"] or prerelease(r["tag_name"])))]
        best = max(releases, key=lambda r: parse(r["tag_name"].lstrip("v")))
        return best["tag_name"].lstrip("v"), best["html_url"]
    if kind == "github-tag":
        tags = [t["name"].lstrip("v") for t in get(f"https://api.github.com/repos/{name}/tags?per_page=100")]
        tags = [t for t in tags if re.fullmatch(r"\d+\.\d+(\.\d+)?", t)]
        return max(tags, key=parse), f"https://github.com/{name}/tags"
    if kind == "github-commit":
        data = get(f"https://api.github.com/repos/{name}/commits?per_page=1")
        date = data[0]["commit"]["committer"]["date"][:10]
        return date.replace("-", "."), f"https://github.com/{name}/commits"
    raise RuntimeError(f"unknown source {kind}")


def check():
    rows = []
    for entry in sorted(REGISTRY.glob("*.json")):
        data = json.loads(entry.read_text())
        if not isinstance(data, dict) or not data.get("releases"):
            continue
        app_id = data["id"]
        recipe = REGISTRY / f"{app_id}.recipe.yaml"
        text = recipe.read_text() if recipe.exists() else ""
        ours = max((r["version"] for r in data["releases"]), key=parse)
        kind, name = source_of(app_id, text, data.get("upstream"))
        row = {"id": app_id, "name": data.get("name", app_id), "flint": ours, "source": kind}
        try:
            latest, link = newest(kind, name, include_pre=prerelease(ours))
            newer = parse(latest) > parse(ours)
            if kind == "github-commit":
                # Rolling projects commit daily; only a month-old pin is news.
                gap = date.fromisoformat(latest.replace(".", "-")) - date.fromisoformat(ours.replace(".", "-"))
                newer = gap.days >= ROLLING_DAYS
            row.update(upstream=latest, link=link, newer=newer)
        except Exception as e:  # network, rate limit, an upstream that moved
            row.update(error=f"{type(e).__name__}: {e}"[:200])
        rows.append(row)
    return rows


def markdown(rows):
    newer = [r for r in rows if r.get("newer")]
    failed = [r for r in rows if "error" in r]
    lines = []
    if newer:
        lines.append(f"{len(newer)} catalog app(s) have a newer upstream release than Flint lists:\n")
        lines.append("| App | In Flint | Upstream | Where |")
        lines.append("|---|---|---|---|")
        for r in newer:
            lines.append(f"| {r['name']} (`{r['id']}`) | {r['flint']} | **{r['upstream']}** | [{r['source']}]({r['link']}) |")
        lines.append("")
        lines.append("To add one: put the release in `registry/<id>.json` (with `change` and notes), run "
                     "`flint recipe lock <id>` and `flint recipe test <id>`, and open a pull request; CI tests it on "
                     "every listed platform. Nothing here changes the registry by itself.")
    else:
        lines.append("Every catalog app is on its newest upstream release.")
    current = [r for r in rows if "upstream" in r and not r.get("newer")]
    if current:
        lines.append("\nUp to date: " + ", ".join(f"{r['name']} {r['flint']}" for r in current) + ".")
    if failed:
        lines.append("\nCould not check:")
        for r in failed:
            lines.append(f"- {r['name']} (`{r['id']}`, {r['source']}): {r['error']}")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--json", help="also write the results as JSON here")
    parser.add_argument("--out", help="write the Markdown here instead of printing it")
    args = parser.parse_args()
    rows = check()
    text = markdown(rows)
    if args.out:
        Path(args.out).write_text(text)
    else:
        sys.stdout.write(text)
    if args.json:
        Path(args.json).write_text(json.dumps(rows, indent=2) + "\n")


if __name__ == "__main__":
    main()
