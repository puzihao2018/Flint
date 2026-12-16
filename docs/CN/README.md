<div align="center">
  <img src="../../branding/app-icon.svg" width="88" alt="Flint 标志" />
  <h1>Flint</h1>
  <p><strong>把本地 AI 工具变成一键启动的服务。</strong><br />从应用市场安装，随时切换版本，任何 Agent 都能调用。</p>

  <p>
    <a href="https://github.com/puzihao2018/Flint/releases/latest"><img alt="最新版本" src="https://img.shields.io/github/v/release/puzihao2018/Flint?include_prereleases&label=release&color=2b4a3f" /></a>
    <img alt="macOS、Windows、Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-supported-2b4a3f" />
    <a href="../../LICENSE"><img alt="MIT 许可证" src="https://img.shields.io/badge/license-MIT-d6a23c" /></a>
    <a href="https://github.com/puzihao2018/Flint/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/puzihao2018/Flint?style=flat&color=d6a23c" /></a>
  </p>

  <p>
    <a href="#安装"><strong>下载</strong></a> ·
    <a href="https://zihaopu.cn/Flint/?lang=zh-CN">网站</a> ·
    <a href="#给-agent-用">给 Agent 用</a> ·
    <a href="../../README.md">English</a>
  </p>

  <img src="../images/hero.gif" width="860" alt="在 Flint 应用市场打开 Docling Serve，安装、启动并复制本地地址。" />
</div>

MinerU、Docling、llama.cpp 这类优秀的本地 AI 工具，往往只提供一份终端教程：要自己搭 Python 环境、等模型下载、记住启动命令、管好端口。Flint 把它们变成看得见的服务：在应用市场选中，点击**安装**，打开开关，它就会一直在固定的 `http://127.0.0.1` 地址上响应，直到你关掉它。不用终端，不用 Docker。

<p align="center"><img src="../images/catalog-zh.png" width="760" alt="Flint 中文界面的应用市场。" /></p>

## 可以运行什么

<!-- catalog:start ref=v0.1.19 -->
| 工具 | 用途 | 接口 | 版本 | 磁盘占用 | 许可证 |
| --- | --- | --- | --- | --- | --- |
| [MinerU](https://github.com/opendatalab/MinerU) | 把 PDF、扫描件和图片解析为 Markdown 和结构化内容。独立环境，本地 HTTP API。 | HTTP API | 4.0.12, 4.1.2 | 约 0.7 GB | MinerU Open Source License (Apache-2.0 with additional terms) |
| [Docling Serve](https://github.com/docling-project/docling-serve) | 通过本地 HTTP API 把 PDF、Word、PowerPoint、HTML 和图片转换为 Markdown、JSON 或 HTML。使用 CPU 运行。 | HTTP API | 1.42.0 | 约 3.9 GB | MIT |
| [llama.cpp server](https://github.com/ggml-org/llama.cpp) | 在本地运行 GGUF 大语言模型，提供 OpenAI 兼容的 HTTP API 和自带的聊天页面。模型可选本地文件或 Hugging Face 仓库。*GPU 构建（CUDA 12、Metal、Vulkan）尚未在真实硬件上验证。* | HTTP API + 网页界面 | 1.1.1 | 约 0.1 GB | MIT |
| [Playwright MCP](https://github.com/microsoft/playwright-mcp) | 让 AI Agent 使用真实浏览器：通过 MCP 打开网页、点击、输入、读取页面和截图。以无界面模式运行 Chromium。 | MCP（Streamable HTTP） | 0.0.87 | 约 1.0 GB | Apache-2.0 |
| [Chroma](https://github.com/chroma-core/chroma) | 用 Chroma 向量数据库存储和检索向量，用于检索增强和 AI 记忆，通过本地 HTTP API 访问。数据保存在服务自己的目录中。 | HTTP API | 1.5.9 | — | Apache-2.0 |
| [ComfyUI](https://github.com/comfyanonymous/ComfyUI) | 在浏览器的可视化编辑器中连接节点，用扩散模型生成图像（以及视频或音频），也可以通过 API 运行保存的工作流。模型需自行提供；暂不支持自定义节点。*GPU 构建（CUDA 13、Metal）尚未在真实硬件上验证。* | HTTP API + 网页界面 | 0.49.1 | 约 7.2 GB | GPL-3.0 |
| [MarkItDown MCP](https://github.com/microsoft/markitdown) | 让 AI Agent 读取文档和网页：把 PDF、Word、PowerPoint、Excel、HTML 等文件或网址转换为 Markdown，以 Streamable HTTP 方式提供 MCP 服务。 | MCP（Streamable HTTP） | 0.0.1a9 | — | MIT |
| [Open WebUI](https://github.com/open-webui/open-webui) | 语言模型的聊天网页，支持聊天记录、文档和提示词。可连接到这里的 llama.cpp server，或任何兼容 OpenAI 的 API。 | HTTP API + 网页界面 | 0.14.0 | 约 3.5 GB | Open WebUI License |
| [SearXNG](https://github.com/searxng/searxng) | 在浏览器中使用的私密元搜索引擎：同时搜索 Google、Bing、DuckDuckGo、Wikipedia 等，不追踪、不建立用户画像。*目前仅支持 macOS、Linux。* | HTTP API + 网页界面 | 2026.12.12 | — | AGPL-3.0-or-later |
| [Speaches](https://github.com/speaches-ai/speaches) | 语音转文字（Whisper）和文字转语音（Kokoro、Piper 音色），提供 OpenAI 兼容的本地 HTTP API。使用 CPU 运行。 | HTTP API | 0.8.3 | — | MIT |

每个工具都在其支持的平台（macOS Apple Silicon、Windows x64、Linux x86-64）上由 CI 测试安装并完成真实请求。磁盘占用为最新版本的环境加下载的模型，以实测最大值计。表格由 `scripts/render-catalog.py` 从 `registry/` 生成。
<!-- catalog:end -->

你也可以添加自己的 Web 应用、HTTP API 或 MCP 服务：选择项目目录并填写启动命令，或导入项目提供的 [`launcher.yaml`](#接入你的工具)。

## 为什么用 Flint

- **一键安装。** 应用市场目前有十个工具，涵盖文档解析、语音、搜索、向量数据库、图像生成，以及用自己的模型聊天的网页。首次打开 Flint 时会推荐三个适合这台电脑的工具。每个条目都会告诉你这台电脑能否运行、占用多少磁盘、使用什么许可证。点击**安装**，Flint 按固定、可复现的依赖锁定搭建独立环境，下载模型，确认 API 正常响应后才标记为就绪。
- **装好就能用。** 运行中的服务会显示**使用方法**：一段可直接复制运行的示例，例如 `curl` 命令、OpenAI 兼容的 Base URL 或 MCP 客户端配置，以及打开网页或 API 文档的按钮。`flint get --json` 也带有同样的示例，Agent 不仅知道工具在哪，还知道怎么调用。
- **工具之间可以协作。** Open WebUI 提供聊天网页，llama.cpp server 运行模型。在 Open WebUI 的服务页把两者连接起来（或运行 `flint connect open-webui llama-cpp`），Flint 每次启动时都会传入当前地址，端口变了也不受影响。**全部启动**会启动所有已安装的服务，被其他服务使用的会先启动。
- **安全地切换版本。** 老客户端还在用 MinerU 旧版 API？在服务页换一个版本即可。Flint 会停止服务、按需安装该版本、启动并做健康检查；任何一步失败都会自动切回原版本。已安装的版本无需重新下载；也可以让两个版本用各自的端口并行运行。**管理已安装的版本**会列出每个版本占用的磁盘空间，并删除不再使用的版本及其模型。
- **常驻后台，不打扰你。** 关闭窗口后服务继续运行。菜单栏（macOS）或托盘（Windows、Linux）可以查看状态、启停服务、复制地址。打开**登录时在后台启动 Flint**，并把服务设为**随 Flint 启动**，需要时它们已经就绪。服务意外停止时 Flint 会自动重启它；出错时会用通俗的话说明原因，并提供从中断处继续下载的**重试**。
- **应用市场持续更新。** 新工具和新版本无需更新 Flint 就会出现：Flint 在启动时和每天下载一次经过签名的应用目录，用发布密钥校验，离线时保留现有目录。你在用的工具有新版本时，服务页、侧边栏和托盘会提示**有可用更新**。更新对话框会显示发布说明，并在 API 有变化时提醒你；更新本质上是一次版本切换，失败会自动回滚。每个服务可以选择提醒（默认）、自动安装补丁更新或不提醒。
- **浅色或深色。** Flint 跟随系统外观，也可以在设置中选择浅色或深色。

<p align="center"><img src="../images/service-running-zh.png" width="640" alt="运行中的 Docling Serve 服务：本地地址和可复制的调用示例。" /> <img src="../images/quick-panel-zh.png" width="200" alt="Flint 快捷面板，列出正在运行的服务及其本地地址。" /></p>
<p align="center"><img src="../images/open-webui.png" width="420" alt="Flint 中的 Open WebUI 服务，已连接到本机运行的 llama.cpp server。" /> <img src="../images/service-running-dark.png" width="420" alt="深色主题下的 Flint，显示运行中的 Docling Serve 服务。" /></p>

## 给 Agent 用

应用里的每个操作都有对应命令。`flint` 连接正在运行的应用（没有桌面环境时用 `flint serve`），等待健康检查通过，加 `--json` 输出 JSON。编程 Agent 和脚本拿到的是一个稳定的地址，而不是一个需要看管的进程。每个服务还会说明怎么调用（`use it`），以及是否有新版本（`update`）。

```console
$ flint add-release playwright-mcp 0.0.87
{
  "endpoint": "http://127.0.0.1:8931/mcp",
  "id": "playwright-mcp",
  "port": 8931
}

$ flint start playwright-mcp          # 等待 MCP 握手通过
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

$ flint switch mineru 4.0.12         # 停止、安装、启动并检查；失败自动回滚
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

$ flint connect open-webui llama-cpp   # Open WebUI 通过本机模型服务聊天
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

$ flint start --all                     # 被使用的服务先启动
docling                  running
llama-cpp                running
mineru                   running
open-webui               running
playwright-mcp           running
```

MCP 服务通过 Streamable HTTP 提供，任何 MCP 客户端都能按 URL 连接。退出码和错误码的说明见[命令行指南](CLI.md)和[给编程 AI 的指南](AI-INTEGRATION.md)。

## 安装

**Flint 0.1.19 · 测试版。** 校验文件见[发布页](https://github.com/puzihao2018/Flint/releases/tag/v0.1.19)。

| 系统 | 下载 |
| --- | --- |
| macOS 13+，Apple Silicon | [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-macOS-arm64.dmg)：打开后将 Flint 拖入「应用程序」 |
| Windows 10/11，x64 | [安装程序（.exe）](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-windows-x64-setup.exe)：为当前用户安装，无需管理员权限 |
| Linux x86-64 | Debian/Ubuntu：[通过 apt 安装](#linux通过-apt-安装)（推荐）或使用 [.deb](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-linux-amd64.deb)。其他发行版：[AppImage](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-linux-amd64.AppImage)（`chmod +x` 后运行） |

每个版本都包含 [`flint` 命令行](CLI.md)。Mac、Windows 和 AppImage 版会从 GitHub Release 自动更新，安装前校验更新包签名；在 Debian 和 Ubuntu 上，Flint 由 apt 随系统其他软件一起更新。

### Linux：通过 apt 安装

在 Debian、Ubuntu 及其衍生发行版上，添加一次 Flint 的签名 apt 软件源，之后新版本会随系统更新一起送达：

```sh
sudo wget -qO /usr/share/keyrings/flint-archive-keyring.gpg https://puzihao2018.github.io/Flint/apt/flint.gpg
printf 'Types: deb\nURIs: https://puzihao2018.github.io/Flint/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/flint-archive-keyring.gpg\n' | sudo tee /etc/apt/sources.list.d/flint.sources >/dev/null
sudo apt update && sudo apt install flint
```

手动安装 .deb 的效果相同：从 0.1.19 起，软件包会自行添加这个软件源，`sudo apt remove flint` 会将其一并移除。.deb 安装的 Flint 没有应用内更新按钮，因为由 apt 负责更新；有新版本时，设置页会显示要运行的命令。如果从 0.1.17 或更早版本的应用内更新失败，请下载并安装一次 0.1.19 的 .deb，之后由 apt 保持 Flint 为最新。

> [!NOTE]
> **安装包暂未进行代码签名。** Mac 版采用 ad-hoc 签名，尚未经过 Apple 公证，首次打开会被拦截：请在「系统设置 → 隐私与安全性」中点击「仍要打开」。Windows 上 SmartScreen 可能提示风险，选择「更多信息 → 仍要运行」。如需确认文件完整，可对照发布页的 SHA-256 校验值。暂不支持 Intel Mac。安装、兼容性与卸载说明见[使用指南](USER-GUIDE.md)。

## 与其他工具的区别

Flint 可以和你已经在用的工具并存。

| 如果你想要… | 可以选择 | Flint 的不同之处 |
| --- | --- | --- |
| 海量社区一键 AI 应用 | [Pinokio](https://github.com/pinokiocomputer/pinokio) | Flint 的应用市场更小、经过审核：每个条目都有固定可复现的依赖锁定、健康检查，并在其支持的每个系统上每周由 CI 测试。每个工具都是常驻服务，地址固定，可切换版本并自动回滚，还提供给 Agent 用的命令行。 |
| 与大模型聊天或提供模型服务 | [LM Studio](https://lmstudio.ai/)、[Ollama](https://ollama.com/) | 它们是出色的模型运行器。Flint 管理模型之外的本地工具，例如文档解析和 MCP 服务，也能把 llama.cpp server 作为其中一个服务运行。 |
| 在容器里运行 MCP 服务 | [Docker MCP Toolkit](https://docs.docker.com/ai/mcp-catalog-and-toolkit/) | Flint 以原生进程运行工具：无需 Docker Desktop，Mac 上的工具可以直接使用 Apple Silicon。它同时管理 Web 应用和 HTTP API，不只是 MCP。 |

## 接入你的工具

随项目提供一个 [`launcher.yaml`](../../examples/python-webapp/launcher.yaml)，任何人都能把它导入 Flint：启动命令、端口、安装步骤和健康检查都写在这个小文件里。应用市场的条目也是数据文件，不需要写 Rust，也不需要发布新版 Flint：`flint recipe init` 生成一份起步配方，`flint recipe lock` 锁定依赖，`flint recipe test` 会像 CI 一样安装、启动、检查并删除它。见[编写配方](RECIPES.md)和[贡献指南](CONTRIBUTING.md)。欢迎在 [Issues](https://github.com/puzihao2018/Flint/issues) 中推荐想加入应用市场的工具。

[接入规范](COMMAND-CONTRACT.md) · [接入指南](AI-INTEGRATION.md) · [Node 示例](NODE-EXAMPLE.md) · [Python/uv 示例](PYTHON-EXAMPLE.md)

## 路线图

- **更多应用**，欢迎推荐。
- **代码签名与 Apple 公证**，以及 Homebrew 安装。
- **在真实硬件上验证 llama.cpp 和 ComfyUI 的 GPU 构建**（CUDA、Vulkan、Metal）。

想要某个工具？[提一个 Issue](https://github.com/puzihao2018/Flint/issues/new)。

## 开发与贡献

需要 Python 3.9+、Node.js 20.19+（推荐 Node 24）和 rustup；macOS 另需 Xcode Command Line Tools，Windows 和 Linux 另需 [Tauri 依赖](https://v2.tauri.app/start/prerequisites/)。Rust 版本由 `rust-toolchain.toml` 固定。

```sh
npm ci
FLINT_DATA_DIR=/tmp/flint-dev npm run desktop
npm test
npm run release:mac      # Windows 和 Linux 上用 release:desktop
```

[贡献指南](CONTRIBUTING.md) · [架构](ARCHITECTURE.md) · [验证范围](VALIDATION.md) · [更新记录](CHANGELOG.md) · [网站与截图](WEBSITE.md)

Flint 采用 [MIT](../../LICENSE) 许可证。应用市场中的工具及其模型保留各自许可证，见上表和[第三方声明](THIRD-PARTY-NOTICES.md)。
