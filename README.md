# Flint

Run web apps, HTTP APIs, and MCP servers on your own computer, on macOS, Windows, or Linux. Add a project once, then use the menu bar or tray to start it, check whether it’s running, or copy its local address. Scripts and coding agents can do the same through the `flint` command line.

[Download](#get-flint) · [Try the interactive demo](https://zihaopu.cn/Flint/?lang=en) · [简体中文](docs/CN/README.md)

![Import a project manifest, start the service, and copy its address. Flint’s menu bar shows an example web app running on port 3000 and a stopped MCP server.](docs/EN/images/menu-bar.png)

**Have a web app?** Import its `launcher.yaml`, or choose the project folder and enter its startup command once. Flint remembers the port and keeps the app running when you close the main window.

**Need a local tool?** Pick a supported release from the catalog. Flint installs its environment and lets you check its health and read its logs from the dashboard.

## Get Flint

**Flint 0.1.15 · alpha.** [Release page](https://github.com/puzihao2018/Flint/releases/tag/v0.1.15) with checksums.

| System | Download |
| --- | --- |
| macOS 13+, Apple Silicon | [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-macOS-arm64.dmg): open it and drag Flint into Applications |
| Windows 10/11, x64 | [Installer (.exe)](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-windows-x64-setup.exe): installs for the current user, no admin rights |
| Linux x86-64 | [.deb](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-linux-amd64.deb) for Debian/Ubuntu, or [AppImage](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-linux-amd64.AppImage) (`chmod +x`, then run) |

Every build includes the [`flint` command line](docs/EN/CLI.md) and updates itself from GitHub releases with one click. Builds are not code-signed yet: the Mac app is ad-hoc signed and **not Apple-notarized**, and Windows SmartScreen may warn (choose **More info → Run anyway**). Intel Macs are not supported yet. First-time MinerU setup downloads dependencies and models. See the [user guide](docs/EN/USER-GUIDE.md) for installation, compatibility, and removal details.

## Bring your app

To make your project importable, ship a [launcher.yaml](examples/python-webapp/launcher.yaml) with its startup command, port setting, and any install steps.

[Integration contract](docs/EN/COMMAND-CONTRACT.md) · [Guide for coding agents](docs/EN/AI-INTEGRATION.md) · [Command line](docs/EN/CLI.md) · [Node example](docs/EN/NODE-EXAMPLE.md) · [Python/uv example](docs/EN/PYTHON-EXAMPLE.md)

**Driving Flint from scripts or agents?** `flint status --json`, `flint start <id>` (waits until healthy), `flint logs <id> -f`, and `flint serve` (Flint without the app) are covered in the [command line guide](docs/EN/CLI.md).

MinerU exposes an HTTP API, not MCP. Custom MCP support currently covers Streamable HTTP, not stdio or legacy SSE.

## Develop and contribute

Install Python 3.9+, Node.js 20.19+ (Node 24 recommended), and rustup, plus Xcode Command Line Tools on macOS or the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) on Windows and Linux. Rust is pinned in `rust-toolchain.toml`.

```sh
npm ci
FLINT_DATA_DIR=/tmp/flint-dev npm run desktop
npm test
npm run release:mac      # or release:desktop on Windows and Linux
```

[Contributing](docs/EN/CONTRIBUTING.md) · [Architecture](docs/EN/ARCHITECTURE.md) · [Validation](docs/EN/VALIDATION.md) · [Changelog](docs/EN/CHANGELOG.md) · [Website development](docs/EN/WEBSITE.md)

Flint is [MIT licensed](LICENSE). Third-party software and models retain their respective licenses; see [third-party notices](docs/EN/THIRD-PARTY-NOTICES.md).
