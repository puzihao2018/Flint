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

<!-- catalog:start ref=v0.1.16 -->
| Tool | What it does | Interface | Versions | Disk | License |
| --- | --- | --- | --- | --- | --- |
| [MinerU](https://github.com/opendatalab/MinerU) | Parse PDFs, scanned documents, and images into Markdown and structured content. Isolated environment, local HTTP API. | HTTP API | 4.0.12, 4.1.2 | ~0.7 GB | MinerU Open Source License (Apache-2.0 with additional terms) |
| [Docling Serve](https://github.com/docling-project/docling-serve) | Convert PDF, Word, PowerPoint, HTML and images to Markdown, JSON or HTML through a local HTTP API. Runs on the CPU. | HTTP API | 1.42.0 | ~3.9 GB | MIT |
| [llama.cpp server](https://github.com/ggml-org/llama.cpp) | Run GGUF language models locally behind an OpenAI-compatible HTTP API, with a built-in chat page. Choose a model file or a Hugging Face repository. *GPU builds (CUDA 12, Metal, Vulkan) not yet verified on real hardware.* | HTTP API + web UI | 1.1.1 | ~0.1 GB | MIT |
| [Playwright MCP](https://github.com/microsoft/playwright-mcp) | Give AI agents a real browser: open pages, click, type, read the page and take screenshots through MCP. Runs Chromium headless. | MCP (Streamable HTTP) | 0.0.87 | ~1.0 GB | Apache-2.0 |

Every tool is installed and answers a real request in testing on macOS (Apple Silicon), Windows x64 and Linux x86-64. Disk is the newest release's environment plus downloaded models, the largest measured. Generated from `registry/` by `scripts/render-catalog.py`.
<!-- catalog:end -->

You can also add any web app, HTTP API or MCP server of your own: point Flint at a folder and a start command, or import the project's [`launcher.yaml`](#add-your-tool).

## Why Flint

<table>
<tr>
<td width="50%" valign="top">

### Install without the terminal

The catalog shows what runs on your machine, how much disk it takes and under which license. Flint builds an isolated environment from pinned, reproducible locks, downloads the models, and checks the API answers before it calls the service ready.

</td>
<td width="50%"><img src="docs/images/package-detail.png" alt="Docling Serve in Flint's catalog: whether it runs here, disk use and license." /></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/version-switch.png" alt="A MinerU service switched from 4.1.2 to 4.0.12, with its check passed and a button to switch back." /></td>
<td width="50%" valign="top">

### Switch versions safely

Need the older MinerU API for a client that hasn't caught up? Pick another version on the service page. Flint stops the service, installs the version if needed, starts it and runs its health check. If anything fails, it switches back on its own. Versions you already installed switch without a download, and you can also run two versions side by side on their own ports.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### Always there, never in the way

Close the window and your services keep running. The menu bar (macOS) or tray (Windows, Linux) shows what's up, starts and stops services, and copies addresses. Turn on **Open Flint when you log in** and mark services to **start with Flint**, and they are ready before you need them.

</td>
<td width="50%"><img src="docs/images/quick-panel.png" alt="Flint's quick panel listing running services with their local addresses." /></td>
</tr>
</table>

## For agents

Everything in the app is also a command. `flint` talks to the running app (or to `flint serve` on a machine without a desktop), waits for health checks, and prints JSON with `--json`. Coding agents and scripts get a stable address instead of a process to babysit.

<!-- agent-session:start -->
```console
$ flint add-release playwright-mcp 0.0.87
$ flint start playwright-mcp-0-0-87          # waits until the MCP handshake passes
Playwright MCP 0.0.87 (playwright-mcp-0-0-87)
  status:   running
  version:  0.0.87+cpu
  endpoint: http://127.0.0.1:8931/mcp

$ flint status
ID                     NAME                   STATUS   PORT  ENDPOINT
docling-1-42-0         Docling Serve 1.42.0   running  5001  http://127.0.0.1:5001
mineru                 MinerU 4.1.2           stopped  8000
playwright-mcp-0-0-87  Playwright MCP 0.0.87  running  8931  http://127.0.0.1:8931/mcp

$ flint mcp-config playwright-mcp-0-0-87     # paste into Claude Code, Cursor, Codex…
{
  "mcpServers": {
    "playwright-mcp": {
      "type": "http",
      "url": "http://127.0.0.1:8931/mcp"
    }
  }
}
```
<!-- agent-session:end -->

MCP servers are served over Streamable HTTP, so any MCP client connects by URL. Exit codes and error codes are documented in the [command line guide](docs/EN/CLI.md) and the [guide for coding agents](docs/EN/AI-INTEGRATION.md).

## Install

**Flint 0.1.16 · alpha.** [Release notes and checksums](https://github.com/puzihao2018/Flint/releases/tag/v0.1.16)

| System | Download |
| --- | --- |
| macOS 13+, Apple Silicon | [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.16/Flint-0.1.16-macOS-arm64.dmg): open it and drag Flint into Applications |
| Windows 10/11, x64 | [Installer (.exe)](https://github.com/puzihao2018/Flint/releases/download/v0.1.16/Flint-0.1.16-windows-x64-setup.exe): installs for the current user, no admin rights |
| Linux x86-64 | [.deb](https://github.com/puzihao2018/Flint/releases/download/v0.1.16/Flint-0.1.16-linux-amd64.deb) for Debian/Ubuntu, or [AppImage](https://github.com/puzihao2018/Flint/releases/download/v0.1.16/Flint-0.1.16-linux-amd64.AppImage) (`chmod +x`, then run) |

Every build includes the [`flint` command line](docs/EN/CLI.md) and updates itself from GitHub releases, checking the update's signature first.

> [!NOTE]
> **Builds are not code-signed yet.** The Mac app is ad-hoc signed and not Apple-notarized, so macOS blocks the first launch: open **System Settings → Privacy & Security** and choose **Open Anyway**. Windows SmartScreen may warn; choose **More info → Run anyway**. Compare the download with the release's SHA-256 checksums if you want to be sure. Intel Macs are not supported yet. See the [user guide](docs/EN/USER-GUIDE.md) for details and removal.

## How it compares

Flint sits next to tools you may already use, and is happy to run alongside them.

| If you want… | Reach for | Where Flint differs |
| --- | --- | --- |
| A huge community library of one-click AI apps | [Pinokio](https://github.com/pinokiocomputer/pinokio) | Flint's catalog is smaller and curated: every entry has pinned, reproducible locks, a health check and CI tests on three systems. Each tool becomes a long-running service with a fixed address, version switching with rollback, and a CLI for agents. |
| To chat with or serve a language model | [LM Studio](https://lmstudio.ai/), [Ollama](https://ollama.com/) | Those are excellent model runners. Flint manages the *other* local tools around them, such as document parsers and MCP servers, and can also run the llama.cpp server as one service among others. |
| MCP servers in containers | [Docker MCP Toolkit](https://docs.docker.com/ai/mcp-catalog-and-toolkit/) | Flint runs tools as native processes: no Docker Desktop, and Mac tools can use Apple Silicon directly. It also manages web apps and HTTP APIs, not only MCP. |

## Add your tool

Ship a [`launcher.yaml`](examples/python-webapp/launcher.yaml) with your project, and anyone can import it into Flint: the start command, port, install steps and health check in one small file. Built-in catalog entries are data too (no Rust needed): see [writing a recipe](docs/EN/RECIPES.md). Ideas for the catalog are welcome as [issues](https://github.com/puzihao2018/Flint/issues).

[Manifest contract](docs/EN/COMMAND-CONTRACT.md) · [Integration guide](docs/EN/AI-INTEGRATION.md) · [Node example](docs/EN/NODE-EXAMPLE.md) · [Python/uv example](docs/EN/PYTHON-EXAMPLE.md)

## Roadmap

- **More catalog entries:** speech-to-text, text-to-speech, web crawling and vector databases are next.
- **A catalog that updates without a new app release**, with signed recipes and a path for community entries.
- **Signed and notarized builds**, and a Homebrew package.
- **Verified GPU builds** for llama.cpp (CUDA, Vulkan, Metal) on real hardware.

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
