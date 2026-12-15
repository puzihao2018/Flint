# Flint 0.1.17 · Four new apps, an online catalog and easier first steps

[简体中文](https://github.com/puzihao2018/Flint/blob/v0.1.17/docs/CN/RELEASE-NOTES.md)

**Four new apps in the catalog.** In CI, each one is installed, started and sent a real request on every system it lists.
- **MarkItDown MCP**: Microsoft's MCP server that turns PDF, Word, Excel, PowerPoint, HTML and web pages into Markdown for AI agents (macOS, Windows, Linux).
- **Chroma**: the open-source vector database for embeddings, retrieval and AI memory, through a local HTTP API (macOS, Windows, Linux).
- **Speaches**: speech to text with Whisper models and text to speech with Kokoro and Piper voices, behind an OpenAI-compatible API (CPU; macOS, Windows, Linux).
- **SearXNG**: a private metasearch engine that queries Google, Bing, DuckDuckGo, Wikipedia and more without tracking you. It answers in JSON too, so agents can use the results (macOS, Linux).

**Easier first steps.**
- **Install** in the catalog adds the app and starts installing it right away, with progress and the steps left on the service page.
- A running service shows **Use it**, with a copyable example such as a `curl` command, an OpenAI-compatible base URL or an MCP client entry. Buttons open its web page or API docs.
- New services are named without the version ("Docling Serve", with the version shown beside it). Services you already have keep their names.
- Plainer wording ("Runs on this computer · CPU", sizes in GB), one Start/Stop button, and catalog cards that show disk space.

**Updates for your apps.** A service shows **Update available** when a newer release exists, and so do the sidebar and the tray menu. The dialog shows the release notes and warns when an API changes. An update is a version switch, so if it fails, Flint rolls back by itself. Under **New versions** on each service, choose **Notify me** (the default), **Install patch updates automatically** or **Don't notify**.

**The catalog updates online.** New apps and releases now arrive without a Flint update. Flint downloads a signed catalog at launch and once a day and checks it with the same key that signs Flint's own updates. When you are offline, or a check fails, it keeps the catalog it already has. Each app says how it was checked on your platform: "Tested weekly in CI" or "Validated by hand on <date>". A hand check stops counting toward **Verified** after six months. You can turn the daily check off under **Settings & storage → App catalog**.

For agents and scripts:
- New commands: `flint update`, `flint update-policy`, `flint catalog --refresh` and `flint catalog-online`.
- `flint get --json` now includes how to use each service (`usage`).
- Contributors can add an app without Rust or a Flint release: `flint recipe init`, `flint recipe lock` and `flint recipe test`. Recipes can also package apps that only run from their own source tree, pinned by SHA-256, with no git clone and no install scripts.

**Please note**
- **GPU builds are still not verified on real hardware.** This covers the llama.cpp Metal, Vulkan and CUDA 12 builds. Speaches runs on the CPU.
- **SearXNG is for macOS and Linux only,** because the upstream project does not support Windows.
- **The first Speaches environment is large**, about 1.4 GB before any models.

**macOS:** open the DMG and drag Flint into Applications, or use **Update to 0.1.17** in Flint. Requires macOS 13 or later on Apple Silicon. The build uses an ad-hoc signature and has not been notarized by Apple.

**Windows:** run `Flint-0.1.17-windows-x64-setup.exe`. It installs for the current user without admin rights. The installer is not code-signed yet, so SmartScreen may warn you; choose **More info**, then **Run anyway**.

**Linux:** install the .deb (`sudo apt install ./Flint-0.1.17-linux-amd64.deb`), or make the AppImage executable and run it. It is built on Ubuntu 22.04.

Every package includes the `flint` command line and in-app updates. Before upgrading by hand, stop active services and quit Flint. Checksums are in SHA256SUMS.txt (macOS), SHA256SUMS-windows-x64.txt and SHA256SUMS-linux-amd64.txt.
