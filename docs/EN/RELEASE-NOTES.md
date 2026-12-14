# Flint 0.1.16 · More apps, version switching and runtimes

[简体中文](https://github.com/puzihao2018/Flint/blob/v0.1.16/docs/CN/RELEASE-NOTES.md)

**Three new apps in the catalog.** Each installs with one click and is installed, started and called in CI on macOS, Windows and Linux.
- **Docling Serve** converts PDF, Office, HTML and image files to Markdown or JSON through a local HTTP API.
- **llama.cpp server** runs GGUF language models behind an OpenAI-compatible API with a built-in chat page. Choose a model file or a Hugging Face repository on the service.
- **Playwright MCP** gives AI agents a real browser over MCP, with a copy-ready client config.

The App catalog is now a grid with search and categories. Each card says whether the app runs on this computer, and with which build.

**Switch versions, LM Studio style.** Pick another version under **Version** on a service. Flint stops the service, installs that version if needed, starts it and checks it. The port, settings and address stay the same. If the new version fails its check, Flint switches back by itself and tells you why. **Run another version alongside** creates a second service instead. MinerU 4.0 and 4.1 keep separate data folders; switching back brings the old one back.

**Runtimes.** Settings & storage → Runtimes lists every installed version with its size, the services using it and when it was last used. Versions in use can't be removed. **Remove unused** frees the rest, and **Repair** reinstalls one. Nothing is deleted automatically.

**Hardware check.** Settings & storage → Hardware (or `flint doctor`) shows your GPUs, VRAM and which of Metal, CUDA, DirectML, Vulkan and ROCm are available.

**Starts with your computer.** Flint can open in the background when you log in. Tick **Start with Flint** on a service to start it whenever Flint starts. Logging out or shutting down now stops services cleanly.

**Ports.** A new service gets its app's usual port, or the next free one. If something else takes the port, the error offers **Use port N instead**.

For agents and scripts, there are new commands: `flint switch`, `flint versions`, `flint runtime get|update|repair|rm`, `flint catalog`, `flint doctor`, `flint model`, `flint port`, `flint mcp-config` and `flint auto-start`. All of them take `--json`. Built-in apps can now be added as data only: a recipe, a catalog entry and locks.

**Please note**
- **GPU builds are not verified on real hardware yet.** The llama.cpp Metal, Vulkan and CUDA 12 builds are labelled as unverified in the app. CI runs the CPU build on Linux, the Metal build on GitHub's Mac runners and the Vulkan build on Windows.
- **Existing MinerU installs migrate on first launch.** They move into the new runtime store (`runtimes/`). Nothing is downloaded again, and models stay where they are. A service that was left running keeps its old folder until a later launch.

**macOS:** open the DMG and drag Flint into Applications, or use **Update to 0.1.16** in Flint. Requires macOS 13 or later on Apple Silicon. The build uses an ad-hoc signature and has not been notarized by Apple.

**Windows:** run `Flint-0.1.16-windows-x64-setup.exe`. It installs for the current user without admin rights. The installer is not code-signed yet, so SmartScreen may warn you; choose **More info**, then **Run anyway**.

**Linux:** install the .deb (`sudo apt install ./Flint-0.1.16-linux-amd64.deb`), or make the AppImage executable and run it. It is built on Ubuntu 22.04.

Every package includes the `flint` command line and in-app updates. Before upgrading by hand, stop active services and quit Flint. Checksums are in SHA256SUMS.txt (macOS), SHA256SUMS-windows-x64.txt and SHA256SUMS-linux-amd64.txt.
