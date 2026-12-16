#!/usr/bin/env python3
"""Build Flint's signed apt repository (suite "stable", component "main", amd64).

    build-apt-repo.py <folder with .deb files> <output folder> [--keep 3]

The output folder is served as-is (GitHub Pages serves it at /apt):

    flint.gpg                          the public key, for Signed-By
    pool/main/f/<package>/*.deb        the newest --keep versions
    dists/stable/{Release,InRelease,Release.gpg}
    dists/stable/main/binary-amd64/Packages(.gz)

The repository is signed with the GPG key in APT_GPG_PRIVATE_KEY (ASCII
armoured, no passphrase). It is a key of its own, not the updater key. Needs
gpg, dpkg-deb and apt-ftparchive (apt-utils).
"""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

SUITE = "stable"
COMPONENT = "main"
ARCH = "amd64"
KEYRING_NAME = "flint.gpg"


def field(deb, name):
    return subprocess.check_output(["dpkg-deb", "--field", str(deb), name], text=True).strip()


def newest(debs, keep):
    """The newest `keep` versions of each package, in dpkg's version order."""
    import functools

    def compare(a, b):
        if subprocess.run(["dpkg", "--compare-versions", a[1], "gt", b[1]]).returncode == 0:
            return 1
        if subprocess.run(["dpkg", "--compare-versions", a[1], "lt", b[1]]).returncode == 0:
            return -1
        return 0

    by_package = {}
    for deb in debs:
        if field(deb, "Architecture") != ARCH:
            raise SystemExit(f"{deb.name} is not {ARCH}")
        by_package.setdefault(field(deb, "Package"), []).append((deb, field(deb, "Version")))
    chosen = []
    for package, versions in sorted(by_package.items()):
        versions.sort(key=functools.cmp_to_key(compare), reverse=True)
        seen = set()
        for deb, version in versions:
            if version in seen:
                raise SystemExit(f"Two .deb files for {package} {version}")
            seen.add(version)
        chosen += [(package, deb) for deb, _ in versions[:keep]]
    return chosen


def gpg(home, *args, **kwargs):
    return subprocess.run(["gpg", "--homedir", str(home), "--batch", "--yes", *args], check=True, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("debs", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--keep", type=int, default=3, help="Versions kept per package (default 3)")
    args = parser.parse_args()
    key = os.environ.get("APT_GPG_PRIVATE_KEY", "").strip()
    if not key:
        parser.error("APT_GPG_PRIVATE_KEY is not set")
    debs = sorted(args.debs.glob("*.deb"))
    if not debs:
        parser.error(f"No .deb files in {args.debs}")

    if args.output.exists():
        shutil.rmtree(args.output)
    for package, deb in newest(debs, args.keep):
        pool = args.output / "pool" / COMPONENT / package[0] / package
        pool.mkdir(parents=True, exist_ok=True)
        shutil.copy2(deb, pool / deb.name)
        print("Added", deb.name)

    binary = args.output / "dists" / SUITE / COMPONENT / f"binary-{ARCH}"
    binary.mkdir(parents=True)
    packages = subprocess.check_output(["apt-ftparchive", "packages", "pool"], cwd=args.output)
    (binary / "Packages").write_bytes(packages)
    subprocess.run(["gzip", "-9nk", str(binary / "Packages")], check=True)
    suite = args.output / "dists" / SUITE
    release = subprocess.check_output([
        "apt-ftparchive",
        "-o", "APT::FTPArchive::Release::Origin=Flint",
        "-o", "APT::FTPArchive::Release::Label=Flint",
        "-o", f"APT::FTPArchive::Release::Suite={SUITE}",
        "-o", f"APT::FTPArchive::Release::Codename={SUITE}",
        "-o", f"APT::FTPArchive::Release::Architectures={ARCH}",
        "-o", f"APT::FTPArchive::Release::Components={COMPONENT}",
        "-o", "APT::FTPArchive::Release::Description=Flint desktop app",
        "release", ".",
    ], cwd=suite)
    (suite / "Release").write_bytes(release)

    with tempfile.TemporaryDirectory() as home:
        os.chmod(home, 0o700)
        gpg(home, "--import", input=key.encode(), capture_output=True)
        secret = subprocess.check_output(
            ["gpg", "--homedir", home, "--batch", "--list-secret-keys", "--with-colons"], text=True)
        fingerprints = [line.split(":")[9] for line in secret.splitlines() if line.startswith("fpr:")]
        if not fingerprints:
            parser.error("APT_GPG_PRIVATE_KEY holds no secret key")
        signer = fingerprints[0]
        sign = ["--pinentry-mode", "loopback", "--passphrase", "", "--local-user", signer, "--digest-algo", "SHA512"]
        gpg(home, *sign, "--clearsign", "--output", str(suite / "InRelease"), str(suite / "Release"))
        gpg(home, *sign, "--armor", "--detach-sign", "--output", str(suite / "Release.gpg"), str(suite / "Release"))
        gpg(home, "--output", str(args.output / KEYRING_NAME), "--export", signer)
        # Check the result the way apt will: against the exported key alone.
        gpgv = ["gpgv", "--keyring", str((args.output / KEYRING_NAME).resolve())]
        subprocess.run([*gpgv, str(suite / "InRelease")], check=True, capture_output=True)
        subprocess.run([*gpgv, str(suite / "Release.gpg"), str(suite / "Release")], check=True, capture_output=True)
    print(f"Signed apt repository in {args.output} with key {signer}")


if __name__ == "__main__":
    main()
