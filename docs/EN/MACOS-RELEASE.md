# Releasing Flint for macOS

[简体中文](../CN/MACOS-RELEASE.md)

The distribution targets Apple Silicon (arm64). Intel requires its own uv executable, dependency locks, and real MinerU testing.

## Local build

On a clean checkout, install Xcode Command Line Tools, Python 3.9+, Node 24, and rustup, then run:

```sh
npm ci
npm test
npm run release:mac
cd release/0.1.14
shasum -a 256 -c SHA256SUMS.txt
```

The DMG contains Flint.app and an Applications shortcut. The ZIP contains the same verified app. The release also includes SHA256SUMS.txt, BUILD-INFO.json, LICENSE, and release notes. User settings, logs, MinerU packages, and models are excluded.

The build checks both the pinned uv archive and executable SHA-256. It gathers third-party notices from locked dependencies, including build dependencies, and ships them in the app resources. Review the inventory when distributing a build.

The default signature is ad hoc. Disclose the absence of Apple Developer ID notarization in the release notes.

## GitHub Actions

.github/workflows/macos.yml tests and packages pull requests and pushes to main on a macos-15 arm64 runner, and builds the Windows installer (windows-2025) and the Linux AppImage and .deb (ubuntu-22.04) with `scripts/release-desktop.py`. A version tag also creates a draft prerelease for review with the assets of all three, and a `latest.json` that covers every signed platform.

1. Verify the repository, owner, visibility, and main CI result.
2. Match versions across package.json, package-lock.json, Cargo.toml, Cargo.lock, and tauri.conf.json. Update both languages of the changelog and release notes.
3. Merge the version bump to main. `.github/workflows/tag-release.yml` then tags the new version (for example v0.1.15) and runs the release build, because a tag created by a workflow does not start other workflows. Pushing the tag by hand still works; the workflow skips versions that already have a tag.
4. Inspect the draft assets, verify the packages and checksums, and publish the prerelease.

The workflow rejects mismatched tags and refuses to overwrite a public release. GitHub's source archives omit uv and models. The build fetches uv with a pinned checksum. See [GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).

## In-app updates

Flint updates itself from GitHub releases with the [Tauri updater](https://v2.tauri.app/plugin/updater/). A tagged build adds `Flint-<version>-macOS-arm64.app.tar.gz`, its minisign signature, and `latest.json` to the draft release. Installed copies look for the newest published (non-draft) release that has `latest.json`, check that the manifest's version matches the tag, download the archive, and install it only if the signature matches the public key built into the app and is bound to that version. Publishing the draft is what releases the update.

One-time setup by the repository owner:

1. Generate the key pair locally and choose a password: `npx tauri signer generate -w ~/.tauri/flint-updater.key`. Back up the private key and password: without them, existing installs can never be updated again.
2. Add two repository secrets: `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/flint-updater.key` and `gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
3. Put the contents of `~/.tauri/flint-updater.key.pub` in `plugins.updater.pubkey` in `src-tauri/tauri.conf.json` and commit it. Builds with an empty key show "can't update itself" instead of checking.

Only tag builds receive the secrets, and they fail without them. `scripts/updater-manifest.py` refuses archives signed by another key or bound to another version. To sign a local build, export the two variables before `npm run release:mac`.

### apt repository (Linux)

Debian and Ubuntu installs are updated by apt, not by the in-app updater. `.github/workflows/pages.yml` builds a signed apt repository from the .debs of the newest three published releases (`scripts/build-apt-repo.py`) and serves it at https://puzihao2018.github.io/Flint/apt with the public key at `/apt/flint.gpg`. Publishing a release reruns that workflow on main (`apt-release.yml`). Release .debs install the matching apt source and key themselves. Both use the `APT_GPG_PRIVATE_KEY` secret: an ASCII-armoured GPG key without a passphrase, separate from the updater key (`gpg --quick-gen-key "Flint apt repository" ed25519 sign never`, then `gpg --armor --export-secret-keys <id> | gh secret set APT_GPG_PRIVATE_KEY`). Keep a backup: a new key would need every apt user to fetch it again. Without the secret, the repository is not published and release .debs do not add the source, but releases still build. Pull requests build every .deb with a throwaway key and test install, upgrade and removal through apt in a clean Ubuntu container (`scripts/smoke/apt-channel.sh`).

The release `latest.json` still lists the signed .deb (`linux-x86_64-deb`), so .deb installs from before the apt repository (0.1.15 to 0.1.17) can update in the app once; the new version adds the apt source, and apt takes over from there.

The updater downloads with its own HTTP client, so macOS does not quarantine the new app and Gatekeeper does not prompt again after an update. Each ad-hoc build has a new code signature, so macOS may ask again for any privacy permission Flint was granted. Replacing an app in `/Applications` that the user can't write to prompts for an administrator password.

## Developer ID and notarization

For a Developer ID release, provide the signing identity and notarization credentials through the build environment. Follow [Tauri's macOS signing guide](https://v2.tauri.app/distribute/sign/macos/). Keep credentials out of the repository.

To package an already signed app:

```sh
python3 scripts/release-macos.py --skip-build --signing preserve
```

This mode rejects ad-hoc signatures and preserves the existing Developer ID signature. Submit the final DMG with xcrun notarytool submit --wait. On success, staple and verify it, then regenerate checksums. The ZIP should contain the stapled app. The repository does not configure Developer ID credentials or automatic notarization.

## Installation check

Drag the app into Applications, eject the DMG, and launch. Check that closing the main window leaves Flint in the menu bar, then reopen it. Use a sample service to test startup, health, a port change, stop, and quit. Verify a real PDF with the selected MinerU release separately from CI. Quit the old app after active tasks finish before upgrading. The data directory persists across app replacements.
