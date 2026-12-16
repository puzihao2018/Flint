# 更新记录

[English](../EN/CHANGELOG.md)

## 未发布

设置中新增「安装命令行工具」，在 macOS 和 Windows 上无需管理员权限即可把 `flint` 加入 PATH；`flint doctor` 会显示它是否在 PATH 中。

服务保持运行。运行中的服务自行停止后会被重新启动（「意外停止时自动重启」，`flint auto-restart`；应用市场中的工具默认开启），每次重试间隔 2 到 32 秒，10 分钟内停止 6 次后放弃并说明原因。健康检查持续失败时，服务会显示检查看到的情况，而不只是“失败”。

新增首次使用欢迎页。没有任何服务时，Flint 会显示简短的欢迎页：说明它能做什么，根据硬件检查推荐三个适合这台电脑的工具（可一键 **安装**），以及 **添加我自己的应用**。第一个安装完成后，服务页会指向 **如何使用**。新的数据目录不再预先添加 MinerU 服务。

服务可以使用其他服务。能调用语言模型的应用会在服务页提供 **连接到 llama.cpp server**（或 `flint connect <id> <other>`）；如果该服务未运行，会提示启动它；如果它的端口变了，应用下次启动时会使用新地址并给出说明。llama.cpp server 是第一个提供方（`openai-api`）；配方用 `uses` 声明可使用的能力，目录用 `provides` 声明提供的能力。

新应用：**Open WebUI** 0.14.0，语言模型的聊天网页（CPU；macOS 14+、Windows、Linux；社区维护）。一键连接到 llama.cpp server。它以单用户方式运行，无需登录（使用这台电脑当前账户的任何人都能打开它，且只在本机监听）。Flint 在每次启动时设定其设置，因此模型服务换了地址也总能找到；如需保留自己的设置，可打开 **保留在 Open WebUI 管理设置中所做的更改**。聊天记录和文档始终保留。配方现在可以提供这类开关（`options`、`flint option`）。它的许可证是 BSD-3-Clause 外加一项条件，并在应用页面中写明：除非部署在任意 30 天内用户少于 50 人或获得作者同意，否则不得移除或更改 “Open WebUI” 名称和标志。目录条目现在可以带有这样的 `licenseNote`。

新应用：**ComfyUI** 0.49.1，基于节点的图像生成编辑器（CPU，或 Apple Silicon 上的 Apple GPU；macOS 14+、Windows、Linux；社区维护）。模型、工作流、输出和设置都保存在服务的数据文件夹中（`--base-directory`）；暂不支持自定义节点，NVIDIA 版本稍后提供。配方可以按运行时变体添加参数（`service.variantArgs`，例如 `--cpu`）。

Python 应用支持 NVIDIA 版本。配方可以为某个变体提供单独的构建和锁文件（`environment.variantIndexes`）；ComfyUI 现在提供 NVIDIA GPU 版本（CUDA 13.2，需要 NVIDIA 驱动 580 或更新），在有 NVIDIA GPU 的电脑上自动选用。它已在 CI 中安装，但尚未在真实的 NVIDIA GPU 上测试，应用页面会说明这一点；NVIDIA 驱动较旧时，应用页面会说明原因并改用 CPU 版本。服务页（以及 GPU 版本启动失败时的错误提示）中的 **改用 CPU 版本** 一键切回，版本列表会显示这台电脑能运行的所有构建。

新增深色主题。Flint 跟随系统的浅色或深色设置，也可以在 设置 → 外观 中选择 **浅色** 或 **深色**；主窗口、快捷面板和标题栏都会随之变化。

新增「全部启动」和「全部停止」，位于服务列表、快捷面板和托盘菜单中（或使用 `flint start --all`、`flint stop --all`）。「全部启动」会启动所有已安装的服务，某个服务使用的服务（例如 Open WebUI 背后的 llama.cpp 服务器）会先启动。在服务页面取消勾选「包含在“全部启动”中」，或运行 `flint in-start-all <id> off`，即可不让它参与。

大小按构建显示：应用市场、应用页面和 `flint catalog` 显示本机将安装的构建所占的磁盘空间（ComfyUI 的 NVIDIA 版本在 Linux 上约 7.2 GB，CPU 版本约 2.6 GB），版本选择器会显示每个构建的大小。

修复：通过 Linux .deb 安装的 Flint 应用内更新失败，提示 “invalid updater binary format”，原因是更新清单只提供了 AppImage。现在发布时也会为 .deb 签名，并为 .deb 安装提供 .deb 更新（通过 dpkg 安装，会要求输入密码）；AppImage 安装的更新方式不变。

在 Debian 和 Ubuntu 上通过 apt 安装。Flint 现在有签名的 apt 软件源（https://puzihao2018.github.io/Flint/apt），.deb 会像 Chrome 和 VS Code 一样自行添加它，新版本会随 `apt upgrade` 和系统更新提示送达；卸载软件包时一并移除软件源。README 中有可直接复制的设置命令。通过 .deb 安装的 Flint 不再自行下载或安装更新：设置页会说明由 apt 更新，有新版本时显示安装命令。`flint doctor` 会报告安装方式（deb、appimage、dmg、nsis）以及由谁更新。AppImage、macOS 和 Windows 版继续使用应用内更新。0.1.15 至 0.1.17 的 .deb 安装还会在应用内更新一次，更新到会添加 apt 软件源的版本。

## 0.1.17 — 2026-12-15

上手更简单。应用市场中的 **安装** 会添加服务并立即开始安装，服务页显示进度和剩余步骤；只有应用有多个版本时才显示版本选择。运行中的服务会显示 **如何使用**：可复制的示例（`curl` 命令、兼容 OpenAI 的 Base URL 或 MCP 客户端配置），以及打开网页或 API 文档的按钮；`flint get` 和 `flint get --json`（`usage`）提供相同内容。新服务的名称不再包含版本（"Docling Serve"，版本显示在旁边；第二个服务为 "Docling Serve 2"，ID 为 `docling-2`），因为版本可以切换；已有服务保留原名称。用词更直白："可在这台电脑上运行 · CPU / Apple GPU / NVIDIA GPU"，大小以 GB 显示，启动/停止合并为一个按钮，应用卡片显示占用空间，字母图标按类别着色。

SearXNG 现在也可以返回 JSON（`/search?q=...&format=json`），方便智能体和脚本使用搜索结果。它的设置保存在服务数据目录中的 `settings.yml`，由 Flint 写入一次，你可以自行修改。配方可以附带这类文件（`files`）。

每个应用现在会说明它在你的平台上是如何检查的："每周在 CI 中测试"或"<日期> 在 <硬件> 上人工验证"（应用页面、`flint catalog`）。超过六个月或针对其他版本的人工验证显示为"近期未检查"，并且不再计入已验证。

新应用：**SearXNG**，私密的元搜索引擎，同时查询 Google、Bing、DuckDuckGo、维基百科等来源且不追踪你（macOS、Linux）。配方现在可以跟随没有发布标签的项目（每个版本登记一个提交），并为服务生成专属密钥（`${secret}`）。

新应用：**Speaches**，通过兼容 OpenAI 的本地 API 和网页，用 Whisper 模型把语音转成文字，并用 Kokoro 和 Piper 音色把文字转成语音（CPU；macOS、Windows、Linux）。这是第一个从自身源码树运行的应用。

配方现在可以打包只能从自身源码树运行的应用（`environment.source`）：Flint 下载按 SHA-256 登记的发布压缩包，解压到运行时中，照常从锁文件安装依赖，并在源码树中运行服务。不使用 git clone，也不运行上游安装脚本。

新应用：**Chroma**，开源向量数据库，用于存储向量嵌入、检索和 AI 记忆，通过本地 HTTP API 访问，数据保存在该服务的文件夹中（macOS、Windows、Linux）。

新应用：**MarkItDown MCP**，微软的 MCP 服务，可把文件和网页（PDF、Word、Excel、PowerPoint、HTML 等）转换为 Markdown 供 AI 智能体使用（macOS、Windows、Linux）。目录条目现在可以自带翻译，在线目录中的应用无需更新 Flint 即可显示译文。

向应用目录添加应用不再需要写 Rust 或发布新版 Flint：`flint recipe init` 生成数据配方起点，`flint recipe lock` 锁定依赖，`flint recipe test` 在临时 Flint 中按 CI 的方式安装、启动、检查并删除。CI 现在会在 macOS、Linux 和 Windows 上测试拉取请求涉及的配方。见贡献指南中的新章节。

应用目录现在可在线更新：新应用和新版本无需更新 Flint 即可出现。Flint 在启动时和每天一次从项目网站下载已签名的目录，用发布密钥校验，离线或检查失败时继续使用当前目录（**设置与存储 → 应用目录**，`flint catalog --refresh`，`flint catalog-online on|off`）。应用标为 **已验证**（每周在列出的每个平台上测试）或 **社区**。

有新版本时，服务会显示**有可用更新**，侧栏和托盘菜单中也会提示。更新对话框会显示发布说明，并在接口变化时提醒（MinerU 4.0 到 4.1）。更新就是切换版本，失败时会自动回滚。每个服务可选择**提醒我**（默认）、**自动安装补丁更新**或**不提醒**。命令行：`flint update [--check] [<id>]` 和 `flint update-policy <id>`。

## 0.1.16 — 2026-12-14

服务现在可以像 LM Studio 那样切换版本。在内置服务页面的**版本**中选择（或 `flint switch <id> <版本>`）：Flint 会停止服务，按需安装该版本，再启动并检查，服务的 ID、端口、设置和地址保持不变。如果新版本未通过检查，Flint 会自动切换回原版本并说明原因；原版本仍保留安装，因此**切换回**很快。数据不兼容的版本（MinerU 4.0 与 4.1）使用各自的数据文件夹，切换回来时恢复。**并行运行其他版本**则会另建一个服务；`flint versions <id>` 列出服务可切换的版本。

**设置与存储 → 运行时**列出每个已安装的版本，以及大小、使用它的服务和最近使用时间。正在使用的版本不能删除；**删除未使用的运行时**释放其余空间，**修复**重新安装某个版本。Flint 从不自动删除。命令行：`flint runtime get | update | repair | rm`。

应用目录新增三个应用，均可一键安装，并在 CI 中于 macOS、Windows 和 Linux 上验证：

- **Docling Serve**：通过本地 HTTP API 把 PDF、Office、HTML 和图片转换为 Markdown 或 JSON（CPU）。
- **llama.cpp server**：运行 GGUF 语言模型，提供兼容 OpenAI 的 API 和内置聊天页面。在服务中选择模型文件或 Hugging Face 仓库（或 `flint model <id> <路径或仓库>`）；选择前显示"需要选择模型"。GPU 版本（Metal、Vulkan、CUDA 12）标注为"尚未在真实硬件上验证"。
- **Playwright MCP**：通过 MCP 让 AI Agent 使用真实浏览器。服务页显示 MCP 地址和可直接粘贴的客户端配置，并带复制按钮（`flint mcp-config <id>`）。

新服务在应用默认端口空闲时使用默认端口，否则使用下一个空闲端口。若服务因端口被其他程序占用而无法启动，错误中会提供**改用端口 N**（JSON 错误中的 `suggestedPort`，或 `flint port <id> <端口>`）。

内置应用现在可以完全用数据描述：`registry/` 中的 launcher.yaml 0.3 配方（受管 Python 环境）、目录条目和依赖锁文件，安装步骤和健康检查响应校验均为声明式。见[编写内置配方](RECIPES.md)。

`flint doctor`（以及「设置与存储」中的「硬件」）显示系统、CPU 架构、glibc、内存、显卡与显存、Metal、CUDA、DirectML、Vulkan、ROCm 是否可用，以及本机可运行的运行时变体（cpu、metal、cuda12、directml、vulkan、rocm）。应用市场的卡片和 `flint catalog` 会说明该应用能否在本机运行、使用哪种运行时；应用包页面还会列出服务提供的能力和许可证。

内置应用改为安装到运行时目录 `runtimes/<应用包>/<版本>+<变体>/`，一个环境可供多个服务共用，后续也可切换。已安装的 MinerU 会在新版本首次启动时自动移入，不会重新下载，模型位置不变。`flint runtime ls` 可列出各运行时的大小及使用它的服务。

应用市场改为卡片网格，支持搜索和分类筛选；点开卡片进入原有的版本选择与部署页面。`flint catalog` 列出内置应用包及其版本（支持 `--json`，Flint 未运行时也可用），`flint add-release <应用包> <版本>` 适用于任意内置应用包。快照中的 `catalog` 改为应用包列表，socket 新增 `catalog` 方法。

Flint 可以在登录系统时于后台启动（「设置与存储」），支持 macOS、Windows 和 Linux，启动后只在菜单栏或托盘中运行，不打开窗口。

服务可以随 Flint 一起启动：在服务页面勾选「随 Flint 启动」，或运行 `flint auto-start <id> on`。`flint serve` 同样会启动这些服务，加 `--no-auto-start` 可跳过。在 macOS 和 Linux 上，注销或关机时现在会像退出一样停止服务；异常退出留下的中断记录，在旧进程已结束且端口空闲时会自动清除。

## 0.1.15 — 2026-12-10

新增 `flint` 命令行和本地 socket：脚本和编程 Agent 可以登记、启动、停止、查看和跟踪服务，输出 JSON 并使用稳定的退出码。`flint serve` 可在不打开应用的情况下运行 Flint。应用和命令行在每个数据目录共用一个 Engine，应用界面改为在状态变化时更新，不再轮询。见[命令行与 Agent 接入](CLI.md)。

发布版本现在除 Mac 应用外还提供 Windows（x64 安装程序）和 Linux（AppImage 与 .deb）版本，均包含 `flint` 命令行和应用内更新。MinerU 4.0.12 和 4.1.2 现在可以使用各自的依赖锁在 Windows x64 和 Linux x64 上安装，CI 每周执行安装并解析测试文件进行验证。

服务日志中 Flint 自己写入的内容，以及命令行和 Agent 收到的消息，现在统一使用英文；应用界面仍跟随你选择的语言。

## 0.1.14 — 2026-12-09

新增从 GitHub Release 一键应用内更新。Flint 在启动时和每天两次检查更新（可关闭），在侧栏、菜单栏面板和设置中显示新版本，校验更新签名后停止服务并重启。标签发布现在会附带签名的更新压缩包和 `latest.json`。

内部结构上，引擎拆分为不依赖桌面框架的 `flint-core` crate，并新增 `flint-platform` 层，在 macOS、Linux 和 Windows 上统一处理进程、端口和 shell 查找。核心已在三个系统上测试；本版仍只发布 macOS 安装包。

## 0.1.13 — 2026-11-02

修复菜单栏面板中的服务图标偏左，包括 MinerU 的字母 M。

## 0.1.12 — 2026-10-30

- 清理 Logo 标语、侧栏宣传语、装饰性标签和重复提示；页面标题改为功能名称，保留配置、状态、错误及操作提示。

## 0.1.11 — 2026-10-30

- 移除没有对应总览页的 Workspace / 工作空间面包屑层级，顶部只展示当前服务或页面名称。

## 0.1.10 — 2026-10-30

- 新增跟随系统、简体中文、English 语言设置，保存偏好并同步主窗口、菜单栏面板及原生托盘菜单。
- 集中双语文案，覆盖服务状态、安装、删除、配置、市场说明和常见诊断，保留用户内容与原始日志。
- 增加翻译键/占位符覆盖、动态错误插值、偏好持久化和保存失败测试。

## 0.1.9 — 2026-10-30

- 实现 launcher.yaml 0.2：应用身份/版本、结构化命令/环境变量、平台声明与显式安装步骤；兼容 0.1。
- HTTP 检查可省略并默认首页；MCP 必须声明端点。新增离线清单校验工具、JSON Schema、AI 接入指南和 Node/Python 可运行示例。
- 自定义项目不再注入 MinerU 专用环境变量；安装失败/取消时保持启动禁用。

## 0.1.8 — 2026-10-30

- 端口预检覆盖 IPv4 / IPv6 的回环与通配监听，macOS 错误附占用进程、PID 和地址。
- 启动时发生端口竞争，或子进程输出 EADDRINUSE 时给出端口冲突提示；旧日志不影响新的失败诊断。

## 0.1.7 — 2026-10-30

- 删除面板增加独立环境、模型和实例数据的分项卸载，并展示文件大小与路径。
- 自动停止受管服务/安装任务后清理；按版本隔离，保留共享运行时和下载缓存。
- 不跟随符号链接删除外部文件；失败时保留登记和重试入口。

## 0.1.6 — 2026-10-30

- 服务详情页增加删除入口，支持 MinerU 和自定义服务；使用原生确认框说明保留文件的范围。
- 阻止删除运行中或有中断记录的服务；删除持久化失败时保留原登记。
- 删除最后一项后保持空列表，可从市场重新添加。

## 0.1.5 — 2026-10-30

- macOS 关闭主窗口后隐藏 Dock 图标，服务与菜单栏继续运行；重新打开恢复主窗口和 Dock。
- 保留 MinerU 4.0.12 / 4.1.2 独立安装与串行权重加载修复。
- 整理独立源码仓库，采用 MIT，加入 macOS DMG / ZIP 打包与 GitHub Release 草稿流程。

## 0.1.4 — 2026-10-30

- 对受管 MinerU 设置 `HF_DEACTIVATE_ASYNC_LOAD=1`，避开 macOS 模型冷启动时观察到的锁等待。

## 0.1.3 — 2026-10-30

- 增加 MinerU 4.0.12，保留 4.1.2；按 Release 隔离环境、模型、配置和端口。

## 0.1.2 — 2026-10-30

- 统一主窗口、应用图标和菜单栏的扁平三横条 F 标识。

## 0.1.0 — 2026-10-29

- 本地 alpha：MinerU 安装、HTTP/MCP HTTP 服务管理、自定义命令与清单导入、菜单栏控制。
