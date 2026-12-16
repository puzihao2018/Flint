# Changelog

[简体中文](../CN/CHANGELOG.md)

## Unreleased

MinerU 4.4.6 is available as a new version next to 4.1.2 and 4.0.12. It keeps the 4.1 Tasks API, so clients of 4.1.2 work unchanged and the data folder is shared; long documents are now split into pages by default, each file must finish within one hour (upstream's new task timeout), and layout and table recognition are better. It needs macOS 14 or newer: on macOS 13 it is shown greyed out with that reason, and 4.1.2 stays the default. A catalog release can now carry its own `requires` for this.

Agents as first-class users. `flint agent-guide` prints a short guide for coding agents: find a tool in the catalog, install it, start it and wait until it is healthy, read its address and examples, read logs, and what each error code means with the next step. It is built from the real command set (a test fails if a command it names is gone, or the docs copy differs), and docs/EN/AGENT-GUIDE.md is the same text as a ready-to-save skill file. The **Use it** box links to it as **Let an agent use this**.

Ask for what is missing. **Request a tool** at the end of the App catalog, and under a search with no results, opens a GitHub form for a new tool (name, official link, how it is started, licence). When a catalog app fails to install, **Report this failure** copies the diagnostics and opens the new "A tool failed to install" form with the app and version filled in.

Easier to read. Hints, labels, ports and other secondary text now have at least 4.5:1 contrast in the light and dark themes (some were under 3:1), and the UI smoke test fails if any text drops below that. After an old version is removed, the service page no longer offers to switch back to it; it offers **Switch to <version> (downloads it again)** instead.

Reporting a problem is one click. **Settings & storage → Report a problem** copies (or saves) a diagnostics report: versions, the hardware check, each service's state and last error, runtimes and recent logs, with secrets and the home folder masked. `flint doctor --bundle` writes the same file, and the GitHub bug form now asks for it.

## 0.1.19 — 2026-12-16

0.1.18 was tagged but never released: its build failed, so its changes ship here.

Clearer failures. When an install or start fails because there is no internet connection, a download broke off, the disk is full or a system library is missing, the service says so in plain words, with what to do next (for a missing library, its name and the command to install it) and a **Retry** button that continues where it stopped: finished downloads are kept, and app archives now resume mid-file. Codes: `fail_no_network`, `fail_download_interrupted`, `fail_disk_full`, `fail_missing_library` (with `retry: "resume"`; the original error stays in `error`).

Old versions can be removed where you look for them. **Manage installed versions** on the service page lists every installed version of that app with its size including models and who uses it, each with **Remove**. The version kept for **Switch back** can now be removed (switching back downloads it again), removing a version also deletes the models only it used (MinerU keeps several GB per version) and says how much space was freed, and Flint asks before deleting service data saved for that version. An old version that is its own service (as each MinerU version was before 0.1.16) goes in one step: **Remove version and service**, after stopping it if it runs (`flint runtime rm --services`). Settings → Runtimes and `flint runtime ls`/`flint versions` show the same sizes and states; `flint runtime rm --data`. Confirmations (remove, quit, install update) now wait for your answer.

One owner of the data folder, no conflict. When `flint serve` already manages the folder, the app opens attached to it and shows the same services, with a note that quitting the app leaves them running; when `flint serve` exits, the app takes over. Started while the app runs, `flint serve` now waits and takes over when the app quits, instead of failing.

**Install command line tool** in Settings puts `flint` on your PATH on macOS and Windows, without admin rights; `flint doctor` says whether it is on PATH.

Services stay up. A running service that stops on its own is restarted (**Restart if it stops unexpectedly**, `flint auto-restart`; on by default for catalog tools), waiting 2 to 32 s between tries and giving up with the reason after 6 stops in 10 minutes. When health checks keep failing, the service shows what the check saw, not just that it failed.

A first-run welcome. With no services, Flint opens on a short welcome: what it does, three tools suggested for this computer (from the hardware check) with one-click **Install**, and **Add my own app**. When that first install finishes, the service page points at **Use it**. A new data folder no longer starts with a MinerU service already added.

Services can use other services. An app that can talk to a language model offers **Connect to llama.cpp server** on its page (or `flint connect <id> <other>`); if that server is stopped it offers to start it, and if its port changes, the app picks up the new address at its next start and says so. llama.cpp server is the first provider (`openai-api`); recipes declare what they `uses` and catalogs what they `provides`.

New app: **Open WebUI** 0.14.0, a chat web page for language models (CPU; macOS 14+, Windows, Linux; Community). Connect it to a llama.cpp server with one click. It runs for one person without a sign-in page (anyone using this computer account can open it; it listens on this computer only). Flint sets its settings at every start, so a moved model server is always found; turn on **Keep changes made in Open WebUI's admin settings** to keep your own instead. Chats and documents are always kept. Recipes can now offer such on/off settings (`options`, `flint option`). Its licence is BSD-3-Clause plus one condition, shown on its page: the "Open WebUI" name and logo may not be removed or changed unless fewer than 50 people use a deployment in any 30 days or the authors agree. Catalog entries can now carry such a `licenseNote`.

New app: **ComfyUI** 0.49.1, the node-based image generation editor (CPU, or the Apple GPU on Apple Silicon; macOS 14+, Windows, Linux; Community). Models, workflows, outputs and settings live in the service's data folder (`--base-directory`); custom nodes are not supported yet, and NVIDIA builds come later. Recipes can add arguments per runtime variant (`service.variantArgs`, e.g. `--cpu`).

NVIDIA builds for Python apps. A recipe can give a variant its own build and lock (`environment.variantIndexes`); ComfyUI now offers an NVIDIA GPU build (CUDA 13.2, NVIDIA driver 580 or newer), picked automatically on computers with an NVIDIA GPU. It installs in CI but has not yet been tested on a real NVIDIA GPU, which its page says; With an older NVIDIA driver, the package page says so and that Flint uses the CPU build. **Use the CPU build instead** on the service page (and in the error, if a GPU build fails to start) switches back in one click, and the version list shows every build this computer can run.

**Start all** and **Stop all**, in the service list, the quick panel and the tray menu (or `flint start --all`, `flint stop --all`). Start all starts every installed service, and the services one uses (such as the llama.cpp server behind Open WebUI) start first. Untick **Include in Start all** on a service, or run `flint in-start-all <id> off`, to leave it out.

Sizes follow the build: the app catalog, package page and `flint catalog` show the disk space of the build Flint would install on this computer (ComfyUI's NVIDIA build is about 7.2 GB on Linux, its CPU build about 2.6 GB), and the version chooser shows each build's size.

Fixed: in-app updates of Flint installed from the Linux .deb failed with "invalid updater binary format", because the update manifest offered only the AppImage. Releases now also sign the .deb and list it for .deb installs (installed through dpkg, which asks for your password); AppImage installs update as before.

Install with apt on Debian and Ubuntu. Flint now has a signed apt repository (https://puzihao2018.github.io/Flint/apt), and the .deb adds it itself, the way Chrome and VS Code do, so new versions arrive with `apt upgrade` and the system's update prompt; removing the package removes the source. The README shows the copy-paste setup. In a .deb install, Flint no longer downloads or installs its own updates: Settings shows that apt updates it and, when a newer version is out, the command that installs it. `flint doctor` reports the install kind (deb, appimage, dmg, nsis) and what updates it. The AppImage, macOS and Windows builds keep the in-app updater. .deb installs of 0.1.15 to 0.1.17 update in the app once more, to the version that adds the apt source.

A dark theme. Flint follows the system's light or dark setting, or choose **Light** or **Dark** in Settings → Appearance; the main window, the quick panel and the title bar all follow.

## 0.1.17 — 2026-12-15

Easier first steps. **Install** in the app catalog adds the service and starts installing at once, with progress and the steps left on the service page; the release picker only appears when an app has several releases. A running service shows **Use it**: a copyable example (a `curl` command, an OpenAI-compatible base URL, or an MCP client entry) and buttons that open its web page or API docs; `flint get` and `flint get --json` (`usage`) carry the same. New services are named without the version ("Docling Serve", version shown beside it; a second one is "Docling Serve 2", ID `docling-2`), since versions can switch; existing services keep their names. Plainer wording: "Runs on this computer · CPU / Apple GPU / NVIDIA GPU", sizes in GB, one Start/Stop button, and the catalog cards show disk space and a letter tile coloured by category.

SearXNG now also answers in JSON (`/search?q=...&format=json`), so agents and scripts can use its results. Its settings live in `settings.yml` in the service's data folder, which Flint writes once and you may edit. Recipes can ship such files (`files`).

Each app now says how it was checked on your platform: "Tested weekly in CI" or "Validated by hand on <date>, <hardware>" (package page, `flint catalog`). A hand validation older than six months, or one for another release, shows as "Not recently checked" and no longer counts toward Verified.

New app: **SearXNG**, a private metasearch engine that queries Google, Bing, DuckDuckGo, Wikipedia and more at once without tracking you (macOS, Linux). Recipes can now follow projects without release tags (each version pins a commit) and give a service its own secret key (`${secret}`).

New app: **Speaches**, speech to text with Whisper models and text to speech (TTS) with Kokoro and Piper voices, through an OpenAI-compatible local API and a web page (CPU; macOS, Windows, Linux). The first app that runs from its own source tree.

Recipes can now package apps that only run from their own source tree (`environment.source`): Flint downloads the release archive pinned by SHA-256, unpacks it into the runtime, installs dependencies from the usual locks and runs the service inside the tree. No git clones and no upstream install scripts.

New app: **Chroma**, the open-source vector database for embeddings, retrieval and AI memory, through a local HTTP API with data kept in the service's folder (macOS, Windows, Linux).

New app: **MarkItDown MCP**, Microsoft's MCP server that turns files and web pages (PDF, Word, Excel, PowerPoint, HTML and more) into Markdown for AI agents (macOS, Windows, Linux). Catalog entries can now carry their own translations, so apps from the online catalog appear translated without a Flint update.

Adding an app to the catalog no longer needs Rust or a Flint release: `flint recipe init` writes a data recipe to start from, `flint recipe lock` pins its dependencies, and `flint recipe test` installs, starts, checks and removes it in a throwaway Flint exactly as CI does. CI now tests the recipes a pull request touches on macOS, Linux and Windows. See the new section in the contributing guide.

The catalog now updates online: new apps and new versions appear without a Flint update. Flint downloads a signed catalog from the project website at launch and daily, verifies it with the release key, and keeps its current catalog when offline or when a check fails (**Settings & storage → App catalog**, `flint catalog --refresh`, `flint catalog-online on|off`). Apps are marked **Verified** (tested every week on each platform they list) or **Community**.

Services now say when a newer release is available: **Update available** on the service, in the sidebar and in the tray menu. The update dialog shows the release notes and warns when the API changes (MinerU 4.0 to 4.1). An update is a version switch, so a failed one rolls back by itself. Each service can **Notify me** (default), **Install patch updates automatically** or **Don't notify**. Command line: `flint update [--check] [<id>]` and `flint update-policy <id>`.

## 0.1.16 — 2026-12-14

Services can now switch version, LM Studio style. Pick a version under **Version** on a built-in service's page (or `flint switch <id> <version>`): Flint stops the service, installs that version if needed, starts it and checks it, keeping the service's ID, port, settings and address. If the new version fails its check, Flint switches back by itself and says why; the old version stays installed, so **Switch back** is quick. Versions whose data is not compatible (MinerU 4.0 and 4.1) keep separate data folders that come back when you switch back. **Run another version alongside** creates a second service instead, and `flint versions <id>` lists what a service can switch to.

**Settings & storage → Runtimes** lists every installed version with its size, the services using it and when it was last used. Versions in use cannot be removed; **Remove unused** frees the rest, and **Repair** reinstalls one. Nothing is deleted automatically. From the command line: `flint runtime get | update | repair | rm`.

Three new apps in the catalog, each installed with one click and checked on macOS, Windows and Linux in CI:

- **Docling Serve**: converts PDF, Office, HTML and image files to Markdown or JSON through a local HTTP API (CPU).
- **llama.cpp server**: runs GGUF language models behind an OpenAI-compatible API, with a built-in chat page. Pick a model file or a Hugging Face repository on the service (or `flint model <id> <path-or-repo>`); until then it shows "Needs a model". GPU builds (Metal, Vulkan, CUDA 12) are labelled "not yet verified on real hardware".
- **Playwright MCP**: gives AI agents a real browser over MCP. Its page shows the MCP address and a paste-ready client config with a copy button (`flint mcp-config <id>`).

A new service now gets its app's usual port when it is free, and otherwise the next free one. When a service cannot start because something else took its port, the error offers **Use port N instead** (`suggestedPort` in JSON errors, `flint port <id> <port>`).

Built-in apps can now be described entirely as data: a launcher.yaml 0.3 recipe with a managed Python environment, a catalog entry and dependency locks in `registry/`, with declarative install steps and health-response checks. See [writing a built-in recipe](RECIPES.md).

`flint doctor` (and Settings & storage → Hardware) shows the OS, CPU architecture, glibc, memory, GPUs and VRAM, which of Metal, CUDA, DirectML, Vulkan and ROCm are available, and the runtime variants this machine can run (cpu, metal, cuda12, directml, vulkan, rocm). Each App catalog card and `flint catalog` now say whether the package runs on this computer and with which runtime, and the package page lists what the service gives you and its license.

Built-in apps now install into a runtime store, `runtimes/<package>/<version>+<variant>/`, so one environment can serve several services and later be switched. Existing MinerU installs move there automatically the first time this version starts; nothing is downloaded again and models stay where they are. `flint runtime ls` lists runtimes with their size and the services using them.

The App catalog is now a grid of cards with search and category filters; each card opens the release picker and install view. `flint catalog` lists the built-in packages and releases (with `--json`, and without a running Flint), and `flint add-release <package> <version>` works for any of them. The snapshot's `catalog` is now a list of packages, and the socket has a `catalog` method.

Flint can open in the background when you log in (Settings & storage), on macOS, Windows and Linux. It starts in the menu bar or tray without a window.

Services can start whenever Flint starts: tick **Start with Flint** on a service, or run `flint auto-start <id> on`. `flint serve` starts them too, unless you pass `--no-auto-start`. On macOS and Linux, logging out or shutting down now stops services the way quitting does, and a record left by an unclean exit is cleared automatically when the old process is gone and its port is free.

## 0.1.15 — 2026-12-10

Added the `flint` command line and a local socket, so scripts and coding agents can add, start, stop, inspect and follow services with JSON output and stable exit codes. `flint serve` runs Flint without the app. The app and the CLI share one engine per data folder, and the app now updates when something changes instead of polling. See [command line and agent access](CLI.md).

Releases now include Windows (x64 installer) and Linux (AppImage and .deb) builds alongside the Mac app, each with the `flint` command line and in-app updates. MinerU 4.0.12 and 4.1.2 now install on Windows x64 and Linux x64 from their own dependency locks, verified weekly by an install-and-parse check in CI.

Flint's own lines in service logs, and CLI and agent messages, are now always in English; the app interface still follows the language you choose.

## 0.1.14 — 2026-12-09

Added one-click in-app updates from GitHub releases. Flint checks at launch and twice a day (can be turned off), shows the new version in the sidebar, menu bar panel, and settings, verifies the update's signature, then stops its services and relaunches. Tagged releases now publish a signed update archive and `latest.json`.

Under the hood, the engine moved into a separate `flint-core` crate with no desktop dependency, and a new `flint-platform` layer handles processes, ports, and shell lookup on macOS, Linux, and Windows. The core is now tested on all three systems; this release still ships for macOS only.

## 0.1.13 — 2026-11-02

Fixed the alignment of service icons in the menu bar panel, including the MinerU “M”.

## 0.1.12 — 2026-10-30
Removed promotional subtitles, decorative labels, and duplicate hints. Pages now use functional titles and retain configuration, status, errors, and actions.

## 0.1.11 — 2026-10-30
Removed the Workspace breadcrumb that lacked a corresponding overview page. The header shows the current service or page.

## 0.1.10 — 2026-10-30
Added system, Simplified Chinese, and English preferences across the main window, menu bar panel, and native tray menu. Centralized translations for service state, installation, removal, configuration, catalog copy, and common diagnostics. Tests cover keys, placeholders, dynamic errors, preference persistence, and failed writes.

## 0.1.9 — 2026-10-30
Added launcher.yaml 0.2 with stable app identity, version, structured commands, environment mappings, platforms, and explicit installation. Version 0.1 remains supported. HTTP checks default to the home page. MCP requires an explicit endpoint. Added offline validation, JSON Schema, integration guidance, and runnable Node and Python examples. Custom projects no longer receive MinerU-specific overrides. Failed or cancelled installation blocks startup.

## 0.1.8 — 2026-10-30
Port preflight checks IPv4 and IPv6 loopback and wildcard listeners. macOS reports the process, PID, and address. Startup identifies port races and EADDRINUSE without attributing errors from an earlier log to a new run.

## 0.1.7 — 2026-10-30
Added separate uninstall choices for managed environments, models, and instance data, with sizes and paths. Flint stops managed operations before cleanup, respects version boundaries, and preserves shared runtimes and downloads. Cleanup avoids following symlinks into external files. A failure leaves the registration available for retry.

## 0.1.6 — 2026-10-30
Added registration removal for MinerU and custom services with native confirmation. This version blocked removal of running or interrupted instances and preserved the record on save failure. An empty list persisted after deleting the final instance. Services could be added again from the catalog.

## 0.1.5 — 2026-10-30
Closing the macOS window hides the Dock icon while keeping the menu and services active. Reopening restores the window and icon. Retained the two isolated MinerU releases and serial loading. Added the standalone MIT repository, DMG/ZIP packaging, and a draft release workflow.

## 0.1.4 — 2026-10-30
Set HF_DEACTIVATE_ASYNC_LOAD=1 for managed MinerU processes to address an observed macOS cold-start lock wait.

## 0.1.3 — 2026-10-30
Added MinerU 4.0.12 alongside 4.1.2 with version-scoped environments, models, configuration, and ports.

## 0.1.2 — 2026-10-30
Unified the main window, app icon, and menu bar around the flat three-bar F mark.

## 0.1.0 — 2026-10-29
Initial local alpha with MinerU installation, HTTP and MCP HTTP service management, custom commands, manifest import, and menu bar controls.
