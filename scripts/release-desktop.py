#!/usr/bin/env python3
"""Build Flint for Windows (NSIS installer) or Linux (AppImage and .deb).

Artifacts land in release/<version>/ under stable names that
scripts/updater-manifest.py understands:

- Flint-<version>-windows-x64-setup.exe
- Flint-<version>-linux-amd64.AppImage and Flint-<version>-linux-amd64.deb

With TAURI_SIGNING_PRIVATE_KEY set, the installer and AppImage also get the
.sig files the in-app updater needs. Both Linux formats are signed, because
the updater installs an update in the format Flint was installed from: a
.deb install takes the .deb (through dpkg), an AppImage takes the AppImage.
macOS uses scripts/release-macos.py.

With APT_GPG_PRIVATE_KEY set (the apt repository key, see
scripts/build-apt-repo.py), the .deb also installs Flint's apt source and its
public key, the way Chrome and VS Code do: one .deb install is enough for later
versions to arrive through `apt upgrade`, and removing the package removes
both. FLINT_APT_URL overrides the repository address (CI tests use a local one).
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
APT_URL = "https://puzihao2018.github.io/Flint/apt"
APT_KEYRING = "/usr/share/keyrings/flint-archive-keyring.gpg"
APT_SOURCES = "/etc/apt/sources.list.d/flint.sources"


def apt_source_files(key, url, folder):
    """The keyring and deb822 source the .deb installs, written into `folder`."""
    with tempfile.TemporaryDirectory() as home:
        os.chmod(home, 0o700)
        gpg = ["gpg", "--homedir", home, "--batch", "--yes"]
        subprocess.run([*gpg, "--import"], input=key.encode(), check=True, capture_output=True)
        public = subprocess.check_output([*gpg, "--export"])
    if not public:
        raise SystemExit("APT_GPG_PRIVATE_KEY holds no key")
    keyring = folder / "flint-archive-keyring.gpg"
    keyring.write_bytes(public)
    sources = folder / "flint.sources"
    sources.write_text(
        "# Flint's apt repository, added by the flint package. Removing the\n"
        "# package removes this file. See https://github.com/puzihao2018/Flint\n"
        "Types: deb\n"
        f"URIs: {url}\n"
        "Suites: stable\n"
        "Components: main\n"
        "Architectures: amd64\n"
        f"Signed-By: {APT_KEYRING}\n"
    )
    return {APT_KEYRING: str(keyring), APT_SOURCES: str(sources)}


def run(*args, **kwargs):
    # npm is npm.cmd on Windows, which only a shell resolves.
    return subprocess.run(list(args), cwd=ROOT, check=True, shell=sys.platform == "win32", **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--require-updater", action="store_true", help="Fail unless TAURI_SIGNING_PRIVATE_KEY is set")
    parser.add_argument("--require-apt", action="store_true", help="Fail unless APT_GPG_PRIVATE_KEY is set (Linux)")
    args = parser.parse_args()
    system = platform.system()
    if system == "Windows":
        name, bundles = "windows-x64", ["nsis"]
    elif system == "Linux":
        name, bundles = "linux-amd64", ["appimage", "deb"]
    else:
        parser.error("Use scripts/release-macos.py on macOS")
    if platform.machine().lower() not in ("amd64", "x86_64"):
        parser.error("Only x86-64 builds are supported for " + system)
    sign_updates = bool(os.environ.get("TAURI_SIGNING_PRIVATE_KEY"))
    if args.require_updater and not sign_updates:
        parser.error("--require-updater needs TAURI_SIGNING_PRIVATE_KEY (see docs/EN/MACOS-RELEASE.md, In-app updates)")
    run(sys.executable, "scripts/check-version.py")
    command = ["npm", "run", "tauri", "--", "build", "--bundles", *bundles]
    config = {"bundle": {}}
    if not sign_updates:
        print("TAURI_SIGNING_PRIVATE_KEY is not set: building without in-app update signatures")
        config["bundle"]["createUpdaterArtifacts"] = False
    apt_key = os.environ.get("APT_GPG_PRIVATE_KEY", "").strip() if system == "Linux" else ""
    apt_url = os.environ.get("FLINT_APT_URL") or APT_URL
    if system == "Linux" and not apt_key:
        if args.require_apt:
            parser.error("--require-apt needs APT_GPG_PRIVATE_KEY")
        print("APT_GPG_PRIVATE_KEY is not set: the .deb will not add Flint's apt source")
    apt_folder = tempfile.TemporaryDirectory()
    if apt_key:
        files = apt_source_files(apt_key, apt_url, Path(apt_folder.name))
        config["bundle"]["linux"] = {"deb": {"files": files}}
        print("The .deb adds the apt source", apt_url)
    if config["bundle"]:
        command += ["--config", json.dumps(config)]
    run(*command, "--", "--locked", env={**os.environ, "APPIMAGE_EXTRACT_AND_RUN": "1"})
    apt_folder.cleanup()

    version = json.loads((ROOT / "package.json").read_text())["version"]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT))
    bundle = Path(metadata["target_directory"]) / "release/bundle"
    outputs = {
        "windows-x64": [(bundle / "nsis" / f"Flint_{version}_x64-setup.exe", f"Flint-{version}-windows-x64-setup.exe", True)],
        "linux-amd64": [
            (bundle / "appimage" / f"Flint_{version}_amd64.AppImage", f"Flint-{version}-linux-amd64.AppImage", True),
            (bundle / "deb" / f"Flint_{version}_amd64.deb", f"Flint-{version}-linux-amd64.deb", True),
        ],
    }[name]
    destination = ROOT / "release" / version
    destination.mkdir(parents=True, exist_ok=True)
    produced = []
    for source, target, updatable in outputs:
        if not source.is_file():
            parser.error(f"Expected {source}")
        shutil.copy2(source, destination / target)
        produced.append(target)
        if updatable and sign_updates:
            signature = source.with_name(source.name + ".sig")
            if not signature.is_file() and source.suffix == ".deb":
                # The bundler signs only the AppImage on Linux. Sign the .deb
                # ourselves, bound to the version as requireSignedVersion needs.
                run("npm", "run", "--silent", "tauri", "--", "signer", "sign", "--app-version", version, str(source))
            if not signature.is_file():
                parser.error(f"Expected the update signature {signature}")
            shutil.copy2(signature, destination / (target + ".sig"))
            produced.append(target + ".sig")
    info = {"version": version, "platform": name, "inAppUpdate": sign_updates, "codeSigning": "none",
            **({"aptSource": apt_url if apt_key else None} if system == "Linux" else {}),
            "uv": json.loads((ROOT / "scripts/uv.lock.json").read_text())["version"],
            "rust": subprocess.check_output(["rustc", "--version"], text=True).strip(),
            "node": subprocess.check_output(["node", "--version"], text=True, shell=sys.platform == "win32").strip()}
    (destination / f"BUILD-INFO-{name}.json").write_text(json.dumps(info, indent=2) + "\n")
    produced.append(f"BUILD-INFO-{name}.json")
    (destination / f"SHA256SUMS-{name}.txt").write_text("".join(
        hashlib.sha256((destination / p).read_bytes()).hexdigest() + "  " + p + "\n" for p in sorted(produced)))
    print("Release prepared:", destination, ", ".join(sorted(produced)))


if __name__ == "__main__":
    main()
