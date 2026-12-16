<div align="center">
  <img src="branding/app-icon.svg" width="88" alt="Flint logo" />
  <h1>Flint</h1>
  <p><strong>Local AI tools as one-click services.</strong><br />Install from a catalog, switch versions, and let any agent call them.</p>

  <p>
    <a href="https://github.com/puzihao2018/Flint/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/puzihao2018/Flint?include_prereleases&label=release&color=2b4a3f" /></a>
    <img alt="macOS, Windows, Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-supported-2b4a3f" />
    <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-d6a23c" /></a>
    <a href="https://github.com/puzihao2018/Flint/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/puzihao2018/Flint?style=flat&color=d6a23c" /></a>
  </p>

  <p>
    <a href="#install"><strong>Download</strong></a> ·
    <a href="https://zihaopu.cn/Flint/">Website</a> ·
    <a href="#for-agents">For agents</a> ·
    <a href="docs/CN/README.md">简体中文</a>
  </p>

  <img src="docs/images/hero.gif" width="860" alt="Flint's app catalog: open Docling Serve, install it, start it, and copy its local address." />
</div>

Great local AI tools such as MinerU, Docling or llama.cpp usually arrive as a terminal recipe: a Python environment to build, a model download to wait for, a server command to remember, and a port to keep track of. Flint turns each one into a service you can see. Pick it in the catalog, press **Install**, flip it on, and it answers at a stable `http://127.0.0.1` address until you turn it off. No terminal, no Docker.

## What you can run

<!-- catalog:start ref=v0.1.19 -->
| Tool | What it does | Interface | Versions | Disk | License |
| --- | --- | --- | --- | --- | --- |
| [MinerU](https://github.com/opendatalab/MinerU) | Parse PDFs, scanned documents, and images into Markdown and structured content. Isolated environment, local HTTP API. | HTTP API | 4.0.12, 4.1.2 | ~0.7 GB | MinerU Open Source License (Apache-2.0 with additional terms) |
| [Docling Serve](https://github.com/docling-project/docling-serve) | Convert PDF, Word, PowerPoint, HTML and images to Markdown, JSON or HTML through a local HTTP API. Runs on the CPU. | HTTP API | 1.42.0 | ~3.9 GB | MIT |
| [llama.cpp server](https://github.com/ggml-org/llama.cpp) | Run GGUF language models locally behind an OpenAI-compatible HTTP API, with a built-in chat page. Choose a model file or a Hugging Face repository. *GPU builds (CUDA 12, Metal, Vulkan) not yet verified on real hardware.* | HTTP API + web UI | 1.1.1 | ~0.1 GB | MIT |
| [Playwright MCP](https://github.com/microsoft/playwright-mcp) | Give AI agents a real browser: open pages, click, type, read the page and take screenshots through MCP. Runs Chromium headless. | MCP (Streamable HTTP) | 0.0.87 | ~1.0 GB | Apache-2.0 |
| [Chroma](https://github.com/chroma-core/chroma) | Store and search embeddings for retrieval and AI memory with the Chroma vector database, through a local HTTP API. Data stays in the service's folder. | HTTP API | 1.5.9 | — | Apache-2.0 |
| [ComfyUI](https://github.com/comfyanonymous/ComfyUI) | Generate images (and video or audio) with diffusion models by connecting nodes in a visual editor in your browser, or run saved workflows through its API. Bring your own models; custom nodes are not supported yet. *GPU builds (CUDA 13, Metal) not yet verified on real hardware.* | HTTP API + web UI | 0.49.1 | ~7.2 GB | GPL-3.0 |
| [MarkItDown MCP](https://github.com/microsoft/markitdown) | Lets AI agents read documents and web pages: converts PDF, Word, PowerPoint, Excel, HTML and other files or URLs to Markdown, as an MCP server over Streamable HTTP. | MCP (Streamable HTTP) | 0.0.1a9 | — | MIT |
| [Open WebUI](https://github.com/open-webui/open-webui) | A chat web page for language models, with chat history, documents and prompts. Connect it to a llama.cpp server here, or to any OpenAI-compatible API. | HTTP API + web UI | 0.14.0 | ~3.5 GB | Open WebUI License |
| [SearXNG](https://github.com/searxng/searxng) | A private metasearch engine in your browser: searches Google, Bing, DuckDuckGo, Wikipedia and many more at once, without tracking or profiling you. *macOS and Linux only for now.* | HTTP API + web UI | 2026.12.12 | — | AGPL-3.0-or-later |
| [Speaches](https://github.com/speaches-ai/speaches) | Speech to text (Whisper) and text to speech (TTS with Kokoro and Piper voices) through an OpenAI-compatible local HTTP API. Runs on the CPU. | HTTP API | 0.8.3 | — | MIT |

Every tool is installed and answers a real request in CI on each platform it supports (macOS on Apple Silicon, Windows x64, Linux x86-64). Disk is the newest release's environment plus downloaded models, the largest measured. Generated from `registry/` by `scripts/render-catalog.py`.
<!-- catalog:end -->

You can also add any web app, HTTP API or MCP server of your own: point Flint at a folder and a start command, or import the project's [`launcher.yaml`](#add-your-tool).

## Why Flint

<table>
<tr>
<td width="50%" valign="top">

### Install with one click

The catalog has ten tools today, from document parsers to speech, search, a vector database, image generation and a chat page for your own models. A new Flint opens with three suggestions that fit your computer. Each entry says whether it runs on your machine, how much disk it takes and under which license. Press **Install**: Flint builds an isolated environment from pinned, reproducible locks, downloads the models, and checks the API answers before it calls the service ready.

</td>
<td width="50%"><img src="docs/images/welcome.png" alt="Flint's welcome page suggesting three tools for this computer, each with an Install button." /></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/use-it.png" alt="A running Docling Serve service with a copyable curl example and buttons to open its API docs." /></td>
<td width="50%" valign="top">

### Use it right away

A running service shows **Use it**: a copyable example that works as is, such as a `curl` command, an OpenAI-compatible base URL or an MCP client entry, and buttons that open its web page or API docs. The same example is in `flint get --json`, so an agent knows how to call the tool, not just where.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### Tools that work together

Open WebUI gives you a chat page; the llama.cpp server runs the model. Connect them on the Open WebUI page (or `flint connect open-webui llama-cpp`) and Flint passes the current address at every start, even after a port changes. **Start all** starts every installed service, the ones others use first.

</td>
<td width="50%"><img src="docs/images/open-webui.png" alt="An Open WebUI service in Flint, connected to the llama.cpp server running on this computer." /></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/version-switch.png" alt="A MinerU service switched from 4.1.2 to 4.0.12: its check passed, a button switches back, and Update available offers 4.1.2 again." /></td>
<td width="50%" valign="top">

### Switch versions safely

Need the older MinerU API for a client that hasn't caught up? Pick another version on the service page. Flint stops the service, installs the version if needed, starts it and runs its health check. If anything fails, it switches back on its own. Versions you already installed switch without a download, and you can also run two versions side by side on their own ports. **Manage installed versions** shows what each one takes on disk and removes the ones you no longer use, models included.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### Always there, never in the way

Close the window and your services keep running. The menu bar (macOS) or tray (Windows, Linux) shows what's up, starts and stops services, and copies addresses. Turn on **Open Flint when you log in** and mark services to **start with Flint**, and they are ready before you need them. If a service stops unexpectedly, Flint restarts it, and when something fails it says why in plain words, with a **Retry** that picks up where the download left off.

</td>
<td width="50%"><img src="docs/images/quick-panel.png" alt="Flint's quick panel listing running services with their local addresses." /></td>
</tr>
<tr>
<td colspan="2" valign="top">

### A catalog that stays current

New tools and new versions arrive without a Flint update: Flint fetches a signed catalog at launch and once a day, checks it against the release key, and keeps the catalog it has when offline. When a newer release of a tool you run comes out, the service, the sidebar and the tray say **Update available**. The update dialog shows the release notes and warns when the API changes, and an update is a version switch, so a failed one rolls back by itself. Each service can notify you (the default), install patch updates on its own, or stay quiet.

</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/service-running-dark.png" alt="Flint in its dark theme, showing a running Docling Serve service." /></td>
<td width="50%" valign="top">

### Light or dark

Flint follows your system's appearance, or you can pick Light or Dark in Settings.

</td>
</tr>
</table>

## For agents

Everything in the app is also a command. `flint` talks to the running app (or to `flint serve` on a machine without a desktop), waits for health checks, and prints JSON with `--json`. Coding agents and scripts get a stable address instead of a process to babysit. Each service also says how to call it (`use it`) and whether a newer release is out (`update`).

<!-- agent-session:start -->
```console
$ flint add-release playwright-mcp 0.0.87
{
  "endpoint": "http://127.0.0.1:8931/mcp",
  "id": "playwright-mcp",
  "port": 8931
}

$ flint start playwright-mcp          # waits until the MCP handshake passes
Playwright MCP (playwright-mcp)
  status:   running
  version:  0.0.87+cpu
  endpoint: http://127.0.0.1:8931/mcp
  restarts if it stops: yes
  pid:      17322
  command:  playwright-mcp --host 127.0.0.1 --port 8931 --browser chromium --headless --output-dir ${dataDir}
  use it:   MCP client config
            {
              "mcpServers": {
                "playwright-mcp": {
                  "type": "http",
                  "url": "http://127.0.0.1:8931/mcp"
                }
              }
            }

$ flint switch mineru 4.0.12         # stops, installs, starts and checks; rolls back on failure
MinerU (mineru)
  status:   running
  version:  4.0.12+cpu
  update:   4.1.2 available (breaking); `flint update mineru`
  switch:   switched to 4.0.12+cpu, check passed
  endpoint: http://127.0.0.1:8000
  restarts if it stops: yes
  pid:      17672
  command:  mineru-kit api-server --host 127.0.0.1 --port 8000 --tier standard
  open:     API docs http://127.0.0.1:8000/docs
  use it:   Check that it is ready
            curl http://127.0.0.1:8000/v1/health

$ flint connect open-webui llama-cpp   # Open WebUI chats through the local model server
Open WebUI (open-webui)
  status:   stopped
  version:  0.14.0+cpu
  uses:     llama-cpp for openai-api (http://127.0.0.1:8080)
  endpoint: http://127.0.0.1:3000
  restarts if it stops: yes
  command:  open-webui serve --host 127.0.0.1 --port 3000
  open:     Chat page http://127.0.0.1:3000/
  use it:   Open in your browser
            http://127.0.0.1:3000

$ flint start --all                     # services others use start first
docling                  running
llama-cpp                running
mineru                   running
open-webui               running
playwright-mcp           running
```
<!-- agent-session:end -->

MCP servers are served over Streamable HTTP, so any MCP client connects by URL. Exit codes and error codes are documented in the [command line guide](docs/EN/CLI.md) and the [guide for coding agents](docs/EN/AI-INTEGRATION.md).

## Install

**Flint 0.1.19 · alpha.** [Release notes and checksums](https://github.com/puzihao2018/Flint/releases/tag/v0.1.19)

| System | Download |
| --- | --- |
| macOS 13+, Apple Silicon | [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-macOS-arm64.dmg): open it and drag Flint into Applications |
| Windows 10/11, x64 | [Installer (.exe)](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-windows-x64-setup.exe): installs for the current user, no admin rights |
| Linux x86-64 | Debian/Ubuntu: [with apt](#linux-install-with-apt) (recommended) or the [.deb](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-linux-amd64.deb). Other distributions: [AppImage](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-linux-amd64.AppImage) (`chmod +x`, then run) |

Every build includes the [`flint` command line](docs/EN/CLI.md). The Mac, Windows and AppImage builds update themselves from GitHub releases, checking the update's signature first; on Debian and Ubuntu, apt updates Flint along with the rest of your system.

### Linux: install with apt

On Debian, Ubuntu and their derivatives, add Flint's signed apt repository once, and new versions arrive with your regular system updates:

```sh
sudo wget -qO /usr/share/keyrings/flint-archive-keyring.gpg https://puzihao2018.github.io/Flint/apt/flint.gpg
printf 'Types: deb\nURIs: https://puzihao2018.github.io/Flint/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/flint-archive-keyring.gpg\n' | sudo tee /etc/apt/sources.list.d/flint.sources >/dev/null
sudo apt update && sudo apt install flint
```

Installing the .deb by hand does the same: the package adds this repository itself, and `sudo apt remove flint` removes it again. There is no in-app update button on .deb installs, because apt updates Flint there; Settings shows the command when a new version is out. If the in-app update from 0.1.17 or earlier fails, download and install the 0.1.19 .deb once; after that apt keeps Flint updated.

> [!NOTE]
> **Builds are not code-signed yet.** The Mac app is ad-hoc signed and not Apple-notarized, so macOS blocks the first launch: open **System Settings → Privacy & Security** and choose **Open Anyway**. Windows SmartScreen may warn; choose **More info → Run anyway**. Compare the download with the release's SHA-256 checksums if you want to be sure. Intel Macs are not supported yet. See the [user guide](docs/EN/USER-GUIDE.md) for details and removal.

## How it compares

Flint sits next to tools you may already use, and is happy to run alongside them.

| If you want… | Reach for | Where Flint differs |
| --- | --- | --- |
| A huge community library of one-click AI apps | [Pinokio](https://github.com/pinokiocomputer/pinokio) | Flint's catalog is smaller and reviewed: every entry has pinned, reproducible locks, a health check and weekly CI tests on each system it supports. Each tool becomes a long-running service with a fixed address, version switching with rollback, and a CLI for agents. |
| To chat with or serve a language model | [LM Studio](https://lmstudio.ai/), [Ollama](https://ollama.com/) | Those are excellent model runners. Flint manages the *other* local tools around them, such as document parsers and MCP servers, and can also run the llama.cpp server as one service among others. |
| MCP servers in containers | [Docker MCP Toolkit](https://docs.docker.com/ai/mcp-catalog-and-toolkit/) | Flint runs tools as native processes: no Docker Desktop, and Mac tools can use Apple Silicon directly. It also manages web apps and HTTP APIs, not only MCP. |

## Add your tool

Ship a [`launcher.yaml`](examples/python-webapp/launcher.yaml) with your project, and anyone can import it into Flint: the start command, port, install steps and health check in one small file. Catalog entries are data too, no Rust and no Flint release needed: `flint recipe init` writes a recipe to start from, `flint recipe lock` pins its dependencies, and `flint recipe test` installs, starts, checks and removes it exactly as CI does. See [writing a recipe](docs/EN/RECIPES.md) and the [contributing guide](docs/EN/CONTRIBUTING.md). Ideas for the catalog are welcome as [issues](https://github.com/puzihao2018/Flint/issues).

[Manifest contract](docs/EN/COMMAND-CONTRACT.md) · [Integration guide](docs/EN/AI-INTEGRATION.md) · [Node example](docs/EN/NODE-EXAMPLE.md) · [Python/uv example](docs/EN/PYTHON-EXAMPLE.md)

## Roadmap

- **More catalog entries**, chosen from your suggestions.
- **Signed and notarized builds**, and a Homebrew package.
- **Verified GPU builds** for llama.cpp and ComfyUI (CUDA, Vulkan, Metal) on real hardware.

Have a tool you'd like to see? [Open an issue](https://github.com/puzihao2018/Flint/issues/new).

## Develop and contribute

Install Python 3.9+, Node.js 20.19+ (Node 24 recommended), and rustup, plus Xcode Command Line Tools on macOS or the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) on Windows and Linux. Rust is pinned in `rust-toolchain.toml`.

```sh
npm ci
FLINT_DATA_DIR=/tmp/flint-dev npm run desktop
npm test
npm run release:mac      # or release:desktop on Windows and Linux
```

[Contributing](docs/EN/CONTRIBUTING.md) · [Architecture](docs/EN/ARCHITECTURE.md) · [Validation](docs/EN/VALIDATION.md) · [Changelog](docs/EN/CHANGELOG.md) · [Website and screenshots](docs/EN/WEBSITE.md)

Flint is [MIT licensed](LICENSE). Tools in the catalog and their models keep their own licenses, listed above and in the [third-party notices](docs/EN/THIRD-PARTY-NOTICES.md).
