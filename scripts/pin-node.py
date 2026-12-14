#!/usr/bin/env python3
"""Pin a Node.js release for kind: node recipes in registry/node.json.

    python scripts/pin-node.py 26.15.0

Reads nodejs.org's SHASUMS256.txt for that release and records the archive
for each platform Flint supports. (Verify the release's signed SHASUMS
separately if you need more than TLS to nodejs.org.)
"""
import json, sys, urllib.request
from pathlib import Path

FILES = {
    "macos-arm64": "node-v{v}-darwin-arm64.tar.gz",
    "linux-x64": "node-v{v}-linux-x64.tar.gz",
    "windows-x64": "node-v{v}-win-x64.zip",
}
version = sys.argv[1].lstrip("v")
base = f"https://nodejs.org/dist/v{version}/"
with urllib.request.urlopen(base + "SHASUMS256.txt", timeout=60) as r:
    sums = dict(reversed(line.split()) for line in r.read().decode().splitlines() if line.strip())
path = Path(__file__).resolve().parent.parent / "registry" / "node.json"
pins = json.loads(path.read_text())
pins["versions"][version] = {
    platform: {"name": name, "url": base + name, "sha256": sums[name]}
    for platform, name in ((p, f.format(v=version)) for p, f in FILES.items())
}
path.write_text(json.dumps(pins, indent=2) + "\n")
print(f"pinned Node.js {version} in {path.name}")
