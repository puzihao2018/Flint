#!/usr/bin/env python3
"""Write latest.json, the in-app update manifest, for a GitHub release.

Every signed update archive in the asset folder (an `.sig` file next to it)
becomes one platform entry. Each signature must come from the key whose public
half is in src-tauri/tauri.conf.json, so a release signed with the wrong
secret fails here instead of on users' machines.
"""
import argparse
import base64
from datetime import datetime, timezone
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
# File name suffix -> (OS, how the updater installs it). Arch comes from the name.
KINDS = [
    (".app.tar.gz", "darwin"),
    (".AppImage", "linux"),
    ("-setup.exe", "windows"),
    (".msi", "windows"),
]
ARCHES = {"arm64": "aarch64", "aarch64": "aarch64", "x64": "x86_64", "x86_64": "x86_64", "amd64": "x86_64"}


def key_id(minisign_text, line):
    """The 8-byte key id inside a minisign public key or signature (base64 text)."""
    lines = minisign_text.strip().splitlines()
    return base64.b64decode(lines[line])[2:10]


def platform_of(name):
    for suffix, os_name in KINDS:
        if name.endswith(suffix):
            arches = [ARCHES[a] for a in re.split(r"[-_.]", name[: -len(suffix)]) if a in ARCHES]
            if len(arches) != 1:
                raise SystemExit(f"Cannot tell the architecture of {name}")
            return f"{os_name}-{arches[0]}"
    raise SystemExit(f"Not an update archive: {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("assets", type=Path, help="Folder with the release assets")
    parser.add_argument("--tag", required=True, help="Release tag, e.g. v0.1.14")
    parser.add_argument("--repository", default="puzihao2018/Flint")
    parser.add_argument("--output", type=Path, help="Defaults to <assets>/latest.json")
    args = parser.parse_args()

    version = json.loads((ROOT / "package.json").read_text())["version"]
    if args.tag != "v" + version:
        parser.error(f"Tag {args.tag} does not match package version {version}")
    pubkey = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["plugins"]["updater"]["pubkey"].strip()
    if not pubkey:
        parser.error("src-tauri/tauri.conf.json has no plugins.updater.pubkey")
    expected = key_id(base64.b64decode(pubkey).decode(), 1)

    platforms = {}
    for sig in sorted(args.assets.glob("*.sig")):
        archive = sig.with_suffix("")
        if not archive.is_file():
            parser.error(f"{sig.name} has no matching archive")
        signature = sig.read_text().strip()
        decoded = base64.b64decode(signature).decode()
        if key_id(decoded, 1) != expected:
            parser.error(f"{sig.name} was not signed by the key in tauri.conf.json")
        if f"\tversion:{version}\t" not in decoded.splitlines()[2] + "\t":
            parser.error(f"{sig.name} is not bound to version {version}")
        platform = platform_of(archive.name)
        if platform in platforms:
            parser.error(f"Two update archives for {platform}")
        platforms[platform] = {
            "signature": signature,
            "url": f"https://github.com/{args.repository}/releases/download/{args.tag}/{archive.name}",
        }
    if not platforms:
        parser.error(f"No signed update archives in {args.assets}")

    manifest = {
        "version": version,
        "notes": f"Flint {version}. Full notes: https://github.com/{args.repository}/releases/tag/{args.tag}",
        "pub_date": datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "platforms": platforms,
    }
    output = args.output or args.assets / "latest.json"
    output.write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"Wrote {output} for {', '.join(sorted(platforms))}")


if __name__ == "__main__":
    main()
