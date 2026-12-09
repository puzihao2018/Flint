# Flint 0.1.14 · macOS alpha

[简体中文](https://github.com/puzihao2018/Flint/blob/v0.1.14/docs/CN/RELEASE-NOTES.md)

Added one-click in-app updates from GitHub releases. Flint checks at launch and twice a day (can be turned off), shows the new version in the sidebar, menu bar panel, and settings, verifies the update's signature, then stops its services and relaunches. Tagged releases now publish a signed update archive and `latest.json`.

Under the hood, the engine moved into a separate `flint-core` crate with no desktop dependency, and a new `flint-platform` layer handles processes, ports, and shell lookup on macOS, Linux, and Windows. The core is now tested on all three systems; this release still ships for macOS only.

Open the DMG and drag Flint into Applications. If upgrading, stop active services and quit Flint first. 0.1.13 and earlier can't update themselves, so install this release by hand once; later releases arrive through **Update to …** in the app. The ZIP contains the same app. Checksums are in SHA256SUMS.txt. This build requires macOS 13 or later on Apple Silicon and uses an ad-hoc signature. It has not been notarized by Apple.
