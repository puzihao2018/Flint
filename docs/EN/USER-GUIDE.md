<div align="center">
  <img src="../../branding/app-icon.svg" width="104" alt="Flint logo" />
  <h1>Flint</h1>
  <p>A local service launcher with isolated installs and a macOS menu bar.</p>
</div>

[简体中文](../CN/USER-GUIDE.md)

Flint brings installation, startup, port configuration, and logs for command-line services into a desktop app. MinerU is the first built-in recipe. You can also add startup commands for existing HTTP APIs, MCP HTTP servers, and web apps.

**Current version: 0.1.19 alpha · macOS (Apple Silicon), Windows x64, Linux x86-64.** Intel Mac builds are not available. Flint uses Tauri 2, Rust, React, and TypeScript and is licensed under [MIT](../../LICENSE).

## Installation and usage

Flint is designed for people who want to host services through a graphical interface. When a project supplies a manifest, import it, install any declared dependencies, and start it without writing code. Flint ships as a DMG for macOS, an installer for Windows, and a .deb or AppImage for Linux.

1. Download Flint from the [0.1.19 release page](https://github.com/puzihao2018/Flint/releases/tag/v0.1.19), which also has SHA-256 checksums. On macOS, open the [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-macOS-arm64.dmg) and drag Flint into Applications. For Windows and Linux, see [below](#windows-and-linux).
2. Open Flint. The first time, it suggests three tools for your computer; click **Install** on one, or go to **App catalog → MinerU** and click **Install** (when an app has several releases, the newest is chosen; pick another under **Select release**). Flint adds the service and starts installing at once; the service page shows the progress and the steps left. The first installation downloads Python, dependencies, and models; time and disk usage depend on the configuration.
3. Click **Start service**, wait for its checks to pass, then use it: **Use it** on the service page has a copyable example (a `curl` command, an OpenAI-compatible base URL, or an MCP client entry), and **Open …** opens its web page or API docs.
4. To change a port, stop the service, edit and save the port, then start it again.

The initial packages use **ad-hoc signing and are not notarized with Apple Developer ID**. macOS may block the first launch. This is not an App Store package; verify the source and the SHA-256 checksums supplied with the release. See the [macOS release guide](MACOS-RELEASE.md) for notarization steps.

The app declares macOS 13 as its minimum version. Installation and parsing have been tested on an Apple Silicon development machine, not across all macOS versions, chips, or memory configurations.

### Windows and Linux

Since 0.1.15, each GitHub release also carries Windows and Linux builds. They run custom services from a `launcher.yaml` like the Mac app does, and the built-in MinerU recipe (both releases) installs there too. MinerU uses ONNX Runtime on these systems instead of PyTorch: DirectML on Windows, and CPU or WebGPU on Linux. CI installs each release on Windows and Ubuntu and parses a test PDF with the flash tier every week. The standard and basic tiers, real documents and GPU acceleration have not been validated there yet. On Linux, MinerU needs glibc 2.34 or newer (Ubuntu 22.04, Debian 12, Fedora 35 or later).

- **Windows 10/11 (x64):** `Flint-<version>-windows-x64-setup.exe` installs for the current user, without administrator rights. The installer is not code-signed yet, so SmartScreen may warn you; choose **More info → Run anyway**. WebView2 is installed if it is missing.
- **Linux (x86-64):** `Flint-<version>-linux-amd64.AppImage` runs without installing (`chmod +x`, then open it). On Debian and Ubuntu, install it with apt (see [Updates](#updates) or the README) or with `Flint-<version>-linux-amd64.deb`: either adds a menu entry and puts `flint` on your PATH. The tray icon needs a desktop with tray support, such as KDE or GNOME with the AppIndicator extension. Without one, closing the window leaves Flint running, and opening Flint again brings it back.

Both include the `flint` [command line](CLI.md).

### Running in the background

Closing the main window hides the Dock icon and leaves Flint in the menu bar while services keep running. Click the menu bar icon for quick controls; reopening the main window restores the Dock icon. **Stop services and quit** stops services launched by Flint. On macOS and Linux, logging out or shutting down stops them the same way.

To have Flint ready after you log in, turn on **Open Flint in the background when you log in** under **Settings & storage**. Flint then starts in the menu bar or tray without opening a window. It registers a login item with your system: a LaunchAgent on macOS, a Run entry on Windows, and an XDG autostart entry (`~/.config/autostart/Flint.desktop`) on Linux. With the AppImage, keep the file where it was when you turned the setting on.

To start a service whenever Flint starts, tick **Start with Flint** on the service's page, or run `flint auto-start <id> on`. Flint starts those services each time it opens, at login or not, and `flint serve` does too. If one cannot start, for example because its port is taken, it shows why and the others still start. When Flint did not get to stop a service last time, it clears that record and starts the service only if the old process has ended and the port is free; otherwise it waits for you to check.

If a running service stops on its own, Flint starts it again (**Restart if it stops unexpectedly**, on by default for catalog tools and off for your own apps). It waits a little longer each time, and after repeated failures in a short time it stops trying and shows the last error. While a service runs, Flint checks it every few seconds; if the checks keep failing it shows **Check failed** with what the check saw.

To start everything at once, use **Start all** (the play button above the service list, in the quick panel, or in the tray menu), or run `flint start --all`. It starts every installed service, and services that another one uses, such as the llama.cpp server behind Open WebUI, start first. Untick **Include in Start all** on a service to leave it out. **Stop all** stops every running service.

### Updates

Flint checks its GitHub releases shortly after launch and twice a day. When a newer release is published, **Update to …** appears in the sidebar, the menu bar panel, and **Settings & storage → Updates**. One click downloads the update, verifies its signature, installs it, stops the services Flint started, and relaunches Flint; if services are running, Flint asks first. Turn off **Check for updates automatically** to only check by hand. Drafts are never offered. Builds released before in-app updates existed (0.1.13 and earlier) must be replaced by hand once.

On Debian and Ubuntu, apt updates Flint instead, from Flint's signed apt repository: new versions come with `sudo apt upgrade` or the system's Software Updater, and Flint shows no update button. When a newer version is out, **Settings & storage → Updates** shows the command that installs it (`sudo apt update && sudo apt install --only-upgrade flint`), and `flint doctor` reports the install kind. From 0.1.19 on, the .deb adds the repository itself (`/etc/apt/sources.list.d/flint.sources` and its key in `/usr/share/keyrings/`), and removing the package removes both. To add it without the .deb:

```sh
sudo wget -qO /usr/share/keyrings/flint-archive-keyring.gpg https://puzihao2018.github.io/Flint/apt/flint.gpg
printf 'Types: deb\nURIs: https://puzihao2018.github.io/Flint/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/flint-archive-keyring.gpg\n' | sudo tee /etc/apt/sources.list.d/flint.sources >/dev/null
sudo apt update && sudo apt install flint
```

### App catalog

New apps and new versions of apps reach Flint without a Flint update. Flint downloads the online catalog from the project website at launch and once a day, checks its signature with the same key that signs Flint's own updates, and only then uses it. When you are offline, or the download or the signature check fails, Flint keeps the catalog it has (the last verified online catalog, or the one built into Flint) and shows why under **Settings & storage → App catalog**, where **Check catalog now** checks by hand and **Check the online catalog daily** turns the checks off. Each app's page says whether it is **Verified** (tested every week in CI, or recently validated by hand, on every platform it lists) or **Community**, which catalog it came from, and how its newest release was checked on your platform: "Tested weekly in CI", "Validated by hand on <date>, <hardware>", or "Not recently checked" (a hand validation older than six months or for another release, which no longer counts toward Verified). Command line: `flint catalog --refresh`, `flint catalog-online on|off`.

### Interface language

Under **Settings & storage → Language**, choose Follow system, 简体中文, or English. Changes apply immediately to the main window and menu bar and are saved in `preferences.json` in the data directory. Chinese system locales use Simplified Chinese; other locales fall back to English. Service names, commands, and raw logs remain unchanged. See [localization maintenance](LOCALIZATION.md) to add a language.

### Light and dark colours

Under **Settings & storage → Appearance**, choose Follow system, Light or Dark. The main window, the quick panel and the title bar change at once, and the choice is saved in `preferences.json`.

### When something fails

For the most common install and start failures, the service says what happened and what to do, with a **Retry** button: no internet connection, a download that broke off, a full disk (with a link to the space used by versions under **Runtimes**), and a missing system library (named, with the command to install it, such as `sudo apt install libgl1`). Retry continues where it stopped: finished package, archive and model downloads are kept. A taken port offers **Use port N and start**.

To report a problem, use **Settings & storage → Report a problem**: **Copy diagnostics** (or **Save as file**, or `flint doctor --bundle`) gives one report with versions, the hardware check, each service's state and recent logs, with secrets and your home folder masked, and **Report a problem on GitHub** opens the issue form that asks for it.

When a catalog app fails to install, **Report this failure** on its page copies the diagnostics and opens the "A tool failed to install" form on GitHub with the app and version filled in; paste the diagnostics there. Missing a tool? **Request a tool** at the end of the App catalog (or under a search with no results) opens a short form asking for its name, official link, how it is started and its licence.

### Removing a service

Click **Remove service** on the service detail page. You can separately select the isolated environment, models for that version, and service data/logs/dedicated cache for removal. Leave all options unchecked to remove only the registration. Running services or installation tasks are stopped first.

The dialog shows sizes and paths for the selected files. Actual reclaimed space can vary because of shared files or filesystem snapshots. Selected files are deleted directly, without going to Trash; if removal fails, the registration is retained for retry. Other MinerU versions, shared Python runtimes, and download caches are preserved. For custom services, Flint removes only its own instance data, never the external project directory. An unresolved record from an interrupted process must still be acknowledged and cleared first.

### MinerU versions

| Release | API | Compatibility |
|---|---|---|
| 4.0.12 | `/v1/uploads`, `/v1/parse/jobs`, ZIP results | Local parsing verified with llm-for-zotero 3.9.15 |
| 4.1.2 | `/v1/tasks` | Requires a client that supports the new Tasks API |

To change the version of a service, pick it under **Version** on the service page and confirm. Flint stops the service, installs that version if needed, starts it and checks it; the port, settings and address stay the same. If the new version fails its check, Flint switches back by itself and says why. The previous version stays installed, so **Switch back** is quick. MinerU 4.0 and 4.1 keep separate data folders: switching between them parks the current folder and brings it back when you switch back. When a newer release of a built-in app is available, the service shows **Update available** (also in the sidebar and the tray menu). **Review and update** lists the release notes and warns when the API changes, as from MinerU 4.0 to 4.1; an update is a version switch, so it rolls back the same way. Under **New versions** on the service page choose **Notify me** (default), **Install patch updates automatically** (applied when Flint starts) or **Don't notify**. New releases currently arrive with Flint updates. **Settings & storage → Runtimes** lists every installed version with its size, the services using it and when it was last used. **Manage installed versions** under **Version** on a service page shows the same for that app: each version with its size including models, and whether this service uses it, another service uses it, or it is only kept for switching back. **Remove** deletes a version with the models only it uses and says how much space it freed; removing the version kept for switching back means switching back downloads it again, and Flint asks before deleting service data saved for that version. A version a service points at is removed by switching or removing that service; when it is another, stopped service (such as an old "MinerU 4.0.12"), **Remove version and service** does both in one step. **Remove unused** frees the space of every version no service uses, and **Repair** reinstalls one from its lock. To run two versions at the same time, use **Run another version alongside**, which creates a second service with its own port. Each version keeps its own environment and model directory. Use the service address shown in Flint; ports are not fixed to 8000 or 8001. MinerU provides an **HTTP API**, not an MCP server. Flint's current recipe does not set an API key for this local API.

On macOS, managed MinerU instances use sequential weight loading by default to avoid an observed lock wait during cold model startup. The verified configuration is **standard + Hugging Face**; other combinations have not received equivalent validation.

## Add your own service

Under **Add service**, enter a name, an existing project directory, a foreground startup command, a port, and a health-check path. For example:

```sh
/path/to/uv run --frozen --no-sync myserver --host 127.0.0.1 --port ${port}
```

`${port}` is replaced with the port configured in Flint. Your program must support the corresponding argument. Flint stops services by sending an interrupt signal, so no separate stop command is needed. Do not use `nohup`, `&`, or daemonize the process.

You can also import a [`launcher.yaml` 0.2 manifest](../../examples/node-webapp/launcher.yaml), with an app ID/version, structured arguments and environment variables, and explicit installation steps. Version 0.1 manifests remain compatible. Importing and saving do not execute code. If the manifest includes installation steps, click **Install dependencies**; all steps must succeed before the service can start. Custom services use an existing project directory, and Flint does not uninstall that project's `node_modules` or `.venv`.

Developer resources: [integration contract](COMMAND-CONTRACT.md) · [instructions for AI](AI-INTEGRATION.md) · [JSON Schema](../../schema/launcher.schema.json) · [Node example](NODE-EXAMPLE.md) · [Python/uv example](PYTHON-EXAMPLE.md).

Run `npm run manifest:check -- /path/to/launcher.yaml` to validate a manifest without executing it. MCP support currently covers Streamable HTTP initialization checks; stdio, legacy SSE, and authenticated probe configuration are not supported.

## Development

Requirements: Xcode Command Line Tools on macOS, or the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) on Windows and Linux, plus Python 3.9+, Node.js 20.19+ (Node 24 via `nvm use` is recommended), and rustup. The repository pins its Rust version in `rust-toolchain.toml`.

```sh
npm ci
npm run desktop      # Download and verify uv, then open the development app
npm test             # Run localization checks and serial Rust tests
npm run release:mac  # Build the app, DMG, ZIP, and checksum files
npm run release:desktop  # On Windows or Linux: the installer or AppImage/.deb
```

Build artifacts go into `release/<version>/` and are not committed to Git. `uv` is downloaded from a pinned official release, with SHA-256 checks for both its archive and binary. End users do not need to install Python or uv in advance, and the uv binary is not committed to the source repository. `Cargo.lock`, `package-lock.json`, and the MinerU dependency locks are committed.

Use a separate data directory for development, for example `FLINT_DATA_DIR=/tmp/flint-dev npm run desktop`. Do not let a second instance or headless validator write to the installed app's data directory while it is running. Separate development data directories still share the single-instance restriction associated with the same application identifier.

## Repository layout

| Location | Contents |
|---|---|
| `src/` | Main window, menu bar quick controls, and shared styles |
| `crates/flint-platform/` | Everything specific to macOS, Linux or Windows: data folder, process trees, port owners, shell and PATH lookup |
| `crates/flint-core/` | Engine with no UI dependency: service lifecycle, managed installs, health checks, manifest import, and the headless `flint-manifest` / `flint-verify` tools |
| `src-tauri/` | Desktop shell: tray, windows, preferences, and Tauri commands that forward to flint-core |
| `registry/` | Supported MinerU release metadata and dependency locks |
| `scripts/` | Build resources, license notices, and macOS packaging |
| `examples/` | Importable example services |
| `.github/` | CI, draft releases, and issue templates |
| `docs/` | Command contract, release recipes, release notes, and validation scope |

On macOS, data is stored in `~/Library/Application Support/local.flint.services/`. This includes apps, models, configuration, caches, and logs. Replacing the application does not delete this data. See [architecture and storage](ARCHITECTURE.md).

## Current support

Available now: multiple built-in MinerU versions, isolated environments, start/stop controls, port configuration, HTTP/MCP HTTP health checks, custom commands, logs, and menu bar controls. The app market is currently a recipe list maintained and shipped with Flint.

Launch at login, automatic restart, multi-service orchestration, and automatic installation of arbitrary GitHub releases are not currently supported.

[Validation scope](VALIDATION.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Third-party notices](THIRD-PARTY-NOTICES.md)
