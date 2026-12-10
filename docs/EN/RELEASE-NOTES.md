# Flint 0.1.15 · macOS, Windows and Linux alpha

[简体中文](https://github.com/puzihao2018/Flint/blob/v0.1.15/docs/CN/RELEASE-NOTES.md)

Flint now runs on Windows and Linux as well as macOS. This release adds a Windows x64 installer and Linux AppImage and .deb packages alongside the Mac app. MinerU 4.0.12 and 4.1.2 install on Windows x64 and Linux x64 from their own dependency locks, and CI installs and parses a test PDF on both every week.

Added the `flint` command line and a local socket, so scripts and coding agents can add, start, stop, inspect and follow services with JSON output and stable exit codes. `flint serve` runs Flint without the app. The app and the CLI share one engine per data folder, and the app now updates when something changes instead of polling. Flint's own lines in service logs, and CLI and agent messages, are now always in English; the interface still follows the language you choose.

**macOS:** open the DMG and drag Flint into Applications, or use **Update to 0.1.15** in Flint 0.1.14. Requires macOS 13 or later on Apple Silicon. The build uses an ad-hoc signature and has not been notarized by Apple.

**Windows:** run `Flint-0.1.15-windows-x64-setup.exe`. It installs for the current user without admin rights. The installer is not code-signed yet, so SmartScreen may warn; choose **More info**, then **Run anyway**.

**Linux:** install the .deb (`sudo apt install ./Flint-0.1.15-linux-amd64.deb`) or make the AppImage executable and run it. Built on Ubuntu 22.04.

Every package includes the `flint` command line and in-app updates. Stop active services and quit Flint before upgrading by hand. Checksums are in SHA256SUMS.txt (macOS) and SHA256SUMS-windows-x64.txt or SHA256SUMS-linux-amd64.txt.
