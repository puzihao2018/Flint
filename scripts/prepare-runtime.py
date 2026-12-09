#!/usr/bin/env python3
"""Stage what the desktop bundle ships next to the app, for one target.

- The pinned uv executable, downloaded from its official release and checked
  against both SHA-256 values in scripts/uv.lock.json. No install script runs.
- The `flint` command line, built from this workspace and named the way Tauri
  expects an external binary: src-tauri/binaries/flint-<target>[.exe].

The target defaults to the Rust host. Set FLINT_TARGET (a Rust target triple)
to stage for another one, e.g. x86_64-apple-darwin on an Apple Silicon Mac.
"""
import hashlib
import io
import json
import os
from pathlib import Path, PurePath
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def host_target():
    info = subprocess.check_output(["rustc", "-vV"], text=True, cwd=ROOT)
    return next(line.split(": ", 1)[1] for line in info.splitlines() if line.startswith("host: "))


def prepare_uv(target):
    lock = json.loads((ROOT / "scripts/uv.lock.json").read_text())
    entry = lock["targets"].get(target)
    if entry is None:
        raise SystemExit(f"No pinned uv for {target}. Supported: {', '.join(sorted(lock['targets']))}")
    windows = "windows" in target
    name = "uv.exe" if windows else "uv"
    destination = ROOT / "src-tauri/resources" / name
    if destination.exists() and digest(destination.read_bytes()) == entry["binarySha256"]:
        destination.chmod(0o755)
        print("Pinned uv verified:", lock["version"], target)
        return
    with urllib.request.urlopen(entry["url"], timeout=120) as response:
        archive = response.read()
    if digest(archive) != entry["archiveSha256"]:
        raise SystemExit("uv archive checksum mismatch")
    if entry["url"].endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(archive)) as z:
            members = [n for n in z.namelist() if PurePath(n).name == name]
            if len(members) != 1:
                raise SystemExit("Expected exactly one uv executable")
            data = z.read(members[0])
    else:
        with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
            members = [m for m in tar.getmembers() if m.isfile() and PurePath(m.name).name == name]
            if len(members) != 1:
                raise SystemExit("Expected exactly one uv executable")
            data = tar.extractfile(members[0]).read()
    if digest(data) != entry["binarySha256"]:
        raise SystemExit("uv binary checksum mismatch")
    destination.parent.mkdir(parents=True, exist_ok=True)
    staged = destination.with_suffix(".download")
    staged.write_bytes(data)
    staged.chmod(0o755)
    os.replace(staged, destination)
    print("Prepared uv", lock["version"], target)


def prepare_cli(target, host):
    command = ["cargo", "build", "--locked", "--release", "-p", "flint-cli"]
    if target != host:
        command += ["--target", target]
    subprocess.run(command, cwd=ROOT, check=True)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT))
    out = Path(metadata["target_directory"])
    if target != host:
        out = out / target
    exe = ".exe" if "windows" in target else ""
    destination = ROOT / "src-tauri/binaries" / f"flint-{target}{exe}"
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(out / "release" / f"flint{exe}", destination)
    print("Prepared flint CLI for", target)


if __name__ == "__main__":
    host = host_target()
    target = os.environ.get("FLINT_TARGET") or host
    prepare_uv(target)
    if "--uv-only" not in sys.argv:
        prepare_cli(target, host)
