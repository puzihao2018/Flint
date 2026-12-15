#!/usr/bin/env python3
"""Copy the results of a Screenshots workflow run into docs/images/.

Reads the base64 tarball the workflow prints into its log, so it works where
artifact storage is unreachable. Needs the GitHub CLI (`gh`).

  python3 scripts/screenshots/fetch.py <run-id>
"""
import base64
import io
import json
import re
import subprocess
import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPO = "puzihao2018/Flint"


def main():
    run = sys.argv[1]
    jobs = json.loads(subprocess.check_output(["gh", "api", f"repos/{REPO}/actions/runs/{run}/jobs"]))
    job = next(j["id"] for j in jobs["jobs"] if j["name"] == "capture")
    log = subprocess.check_output(["gh", "api", f"repos/{REPO}/actions/jobs/{job}/logs"], text=True)
    lines, inside = [], False
    for line in log.splitlines():
        text = re.sub(r"^\S+Z ", "", line)
        if text == "BEGIN FLINT SCREENSHOTS":
            inside = True
        elif text == "END FLINT SCREENSHOTS":
            break
        elif inside:
            lines.append(text.strip())
    if not lines:
        sys.exit("No screenshots in that run's log")
    out = ROOT / "docs" / "images"
    with tarfile.open(fileobj=io.BytesIO(base64.b64decode("".join(lines))), mode="r:gz") as tar:
        members = [m for m in tar.getmembers() if m.isfile() and "/" not in m.name.removeprefix("./")]
        tar.extractall(out, members=members, filter="data")
    for m in members:
        print("wrote", (out / m.name).resolve().relative_to(ROOT))


if __name__ == "__main__":
    main()
