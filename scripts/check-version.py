#!/usr/bin/env python3
"""Reject inconsistent package versions and tags before building a release."""
import json
import os
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
version = json.loads((root / "package.json").read_text())["version"]
assert re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?", version), "Invalid version"
lock = json.loads((root / "package-lock.json").read_text())
assert lock["version"] == lock["packages"][""]["version"] == version, "npm lock version mismatch"
assert json.loads((root / "src-tauri/tauri.conf.json").read_text())["version"] == version, "Tauri version mismatch"
# Every crate inherits the workspace version.
cargo = (root / "Cargo.toml").read_text()
assert re.search(r'(?m)^version = "([^"]+)"', cargo).group(1) == version, "Cargo version mismatch"
for crate in ("src-tauri", "crates/flint-core", "crates/flint-platform", "crates/flint-cli"):
    assert re.search(r"(?m)^version\.workspace = true$", (root / crate / "Cargo.toml").read_text()), f"{crate} must inherit the workspace version"
cargo_lock = (root / "Cargo.lock").read_text()
for name in ("service-launcher", "flint-core", "flint-platform", "flint-cli"):
    assert re.search(rf'name = "{name}"\nversion = "([^"]+)"', cargo_lock).group(1) == version, "Cargo lock version mismatch"
release_tag = os.environ.get("RELEASE_TAG") or (
    os.environ.get("GITHUB_REF_NAME") if os.environ.get("GITHUB_REF_TYPE") == "tag" else None)
if release_tag:
    assert release_tag == "v" + version, "Tag must match package version"
print("Version verified:", version)
