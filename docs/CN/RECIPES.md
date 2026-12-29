# 编写内置配方

[English](../EN/RECIPES.md)

安装到 Flint 受管 Python 环境中的内置应用不需要写 Rust，只需在 `registry/` 中放入三类文件，构建 Flint 时会自动收录：

| 文件 | 内容 |
|---|---|
| `<id>.recipe.yaml` | 如何安装和运行：launcher.yaml schema 0.3，`environment.mode: managed` |
| `<id>.json` | 目录条目：名称、英文描述、上游地址、许可证、`exposes`、分类、`support` 平台和各版本（见[版本配方](RELEASES.md)）；某个版本无法读取旧版本的数据文件夹时，为它设置 `dataCompat` 组；`change`（patch、minor 或 breaking）说明相对上一个版本的变化。可选的 `licenseNote` 用一句直白的话说明许可证中的特殊条款（显示在许可证下方，可在 `translations` 中翻译）。可选的 `provides` 列出其他服务可以使用它的能力（`["openai-api"]`，见下文 `uses`）。可选的 `translations`（`{"zh-CN": {"<英文描述或说明>": "<译文>"}}`）无需更新 Flint 即可翻译该条目。可选的 `usage` 说明运行中的服务如何使用：`open` 为服务上可打开的页面（`[{"label": "API docs", "path": "/docs"}]`），`examples` 为可复制的示例（`[{"title": "…", "text": "curl ${baseUrl}/…"}]`，会填入 `${baseUrl}`、`${endpoint}` 和 `${port}`）。MCP 服务会自动附带客户端配置 |
| `<id>-<版本>-<平台>[-<变体>].lock` | 每个版本和平台（`macos-arm64`、`linux-x64`、`windows-x64`）的锁定依赖，可按运行时变体分别提供 |

## recipe.yaml

```yaml
schemaVersion: "0.3"
id: example
environment:
  mode: managed
  kind: python-uv
  python: "3.12"
  # 生成锁文件所依据的依赖，以及保证可复现的截止时间。
  packages: ["example-server==${version}"]
  lockedAt: "2026-12-14T00:00:00Z"
  # 各平台额外的软件包索引，生成锁文件和安装时都会使用。
  indexes:
    linux-x64: ["https://download.pytorch.org/whl/cpu"]
# 按优先顺序列出运行时变体；Flint 安装本机支持的第一个（见 `flint doctor`），通常以 cpu 结尾。
variants: [cuda12, cpu]
parameters:
  port:
    default: 5001
# 应用所有进程的额外环境变量。
env:
  EXAMPLE_HOME: "${dataDir}"
# 依赖安装后执行的步骤，会显示在应用包页面。
install:
  - script: example-tools
    args: [models, download, --to, "${cacheDir}"]
    label: Download models
service:
  protocol: http-api          # 或 mcp-http
  run:
    script: example-serve     # 环境中的命令行入口
    args: [--host, "${host}", --port, "${port}"]
  healthPath: /health
  # 对健康检查响应 JSON 的检查，必须全部满足。
  check:
    - path: status
      equals: ok
    - path: version
      equals: "${version}"
    - path: models.0.id
      exists: true
```

每条命令（`run` 或安装步骤）必须且只能指定以下之一：

- `script`：受管环境中的命令行入口。Flint 通过环境自带的 Python 调用它，因此运行时被移动或共用后仍可使用。不要写环境内部的路径。
- `module`：执行 `python -m <module>`。
- `program`：其他程序，查找方式与终端相同。

参数是数据，不会作为 shell 代码执行。可用占位符：`${port}`、`${host}`、`${dataDir}`（实例数据目录）、`${cacheDir}`（实例缓存目录），从源码树运行的应用还可用 `${sourceDir}`。`${secret}` 是 Flint 为每个服务生成一次的随机密钥，保存在实例目录中（仅所有者可读），重启和切换版本后保持不变；它只能用于 `env`，不能用于参数，也不会出现在预览或日志中。`check` 中的 `equals` 还可使用 `${version}`，即正在运行的版本。

`files`（可选）把数据目录中的路径映射到一段文本，Flint 会在服务首次启动前写入该文件，例如应用通过 `env` 变量读取的设置文件（`SEARXNG_SETTINGS_PATH: "${dataDir}/settings.yml"`）。已存在的文件不会被覆盖，用户可以自行修改；路径必须位于数据目录内。

`uses`（可选）让服务使用用户为它连接的另一个服务，例如聊天应用使用 llama.cpp 服务器。每个键是其他应用在目录 `provides` 中列出的能力（目前为 `openai-api`），其 `env` 指定接收地址的环境变量：

```yaml
uses:
  openai-api:
    env:
      OPENAI_API_BASE_URL: "${use.baseUrl}/v1"
```

`${use.baseUrl}`（`http://127.0.0.1:<端口>`）、`${use.endpoint}` 和 `${use.port}` 在本服务每次启动时从另一个服务读取，因此端口变化会在下次启动时生效，并写入日志。未连接时不设置这些变量，应用使用自己的默认值。用户可以在服务页或用 `flint connect <id> <other>` 连接服务。

`environment.variantIndexes`（可选，python-uv）为某个变体提供单独的构建，例如 `cuda13` 使用 CUDA 版 PyTorch：按平台列出替代 `indexes` 的包索引。该变体有自己的锁文件 `<id>-<version>-<platform>-<variant>.lock`，并且只在列出的平台上提供。在有人用真实硬件运行过之前，把它列入目录的 `unverifiedVariants`；CI 会安装它时再列入 `ciVariants`：CI 运行 `flint recipe test <id> --variant cuda13`，在没有该硬件的机器上安装这个构建，并运行 `scripts/smoke/<id>-<variant>.py --runtime <文件夹>` 代替启动。应用页面会显示“在 CI 中可以安装，但尚未在真实的 NVIDIA GPU 上测试”，每个服务都提供 **改用 CPU 版本**。

`smokeVariant`（可选，目录）按平台指定 CI 冒烟测试运行的变体，用于运行器无法运行 Flint 本会选择的变体的情况：GitHub 的 macOS 运行器是虚拟机，没有可供 PyTorch 使用的 Metal 设备，因此 ComfyUI 在 macOS 上的冒烟测试运行 `cpu` 构建（`{"macos-arm64": "cpu"}`），`metal` 仍列在 `unverifiedVariants` 中。

`service.variantArgs`（可选）在服务以某个变体运行时追加普通参数，例如对默认需要 GPU 的应用使用 `{cpu: [--cpu]}`。

`options`（可选）是用户可以按服务在服务页或用 `flint option <id> <name> on|off` 切换的开关。每项有 `label`（英文，在目录的 `translations` 中翻译）、可选的一行 `help`、`default`，以及开启（`on`）或关闭（`off`）时设置的 `env`：

```yaml
options:
  keep-admin-settings:
    label: Keep changes made in Open WebUI's admin settings
    help: When this is on, a changed llama.cpp server address must be updated in Open WebUI's settings by hand.
    default: false
    env:
      on: {ENABLE_PERSISTENT_CONFIG: "True"}
      off: {ENABLE_PERSISTENT_CONFIG: "False"}
```

`dataUpgrades`（可选）列出会单向升级旧组数据（例如数据库迁移）的数据组（目录中的 `dataCompat`）。首次切换到这类组时使用数据的副本，原数据保留给旧版本；切换前会先请用户确认（见[版本](RELEASES.md)）。只要新版本运行过之后旧版本就无法打开数据，就应给该版本设置新的 `dataCompat` 并使用它：

```yaml
dataUpgrades:
  "0.14.2": [default]
```

## 锁文件

`uv run --with pyyaml python scripts/lock-recipe.py <id>` 会为每个版本和 `support` 中的每个平台生成 `<id>-<版本>-<平台>.lock`，依据 `packages`、`python`、该平台的 `indexes` 和 `lockedAt`。Linux 目标遵循目录中的 `requires.glibc`，macOS 遵循 `requires.macos`。加 `--check` 校验已提交的锁文件，CI 会执行。对 python-uv，`<id>.json` 中的版本可以设置自己的 `lockedAt`，这样在新版本发布后加入它时，旧版本的锁文件保持不变。

## Flint 如何使用它

1. 选择运行时变体并创建 `runtimes/<id>/<版本>+<变体>/`（见[架构](ARCHITECTURE.md)）。
2. 用 uv 和指定 Python 创建环境，再按锁文件 `uv pip sync`（附带该平台的额外 `indexes`）：优先使用 `<id>-<版本>-<平台>-<变体>.lock`，否则使用 `<id>-<版本>-<平台>.lock`。
3. 按顺序执行安装步骤，每步以其 label 显示为一个阶段。
4. 启动 `service.run`，等待 `healthPath` 返回 2xx（MCP 服务需完成 initialize 握手），再执行所有 `check`。

每个进程的 `HF_HOME` 都指向 Flint 共享缓存，Hugging Face 下载可在应用间复用。

## 二进制应用（kind: binary）

直接发布可执行文件的应用（如 llama.cpp）使用 `kind: binary`。Flint 下载本平台、本变体的发布压缩包，SHA-256 与登记值不符即拒绝，然后解压到 `runtimes/<id>/<version>+<variant>/files/`。

```yaml
environment:
  mode: managed
  kind: binary
  github: ggml-org/llama.cpp       # 发布压缩包所在的 GitHub 仓库
  tag: "v${version}"               # 版本对应的发布标签
  assetsTagFile: nightly-tag.txt   # 可选：其内容指明存放压缩包的发布
  assets:                          # 各平台、各变体的资源文件名模式
    linux-x64:
      cpu: ["llama-${tag}-bin-ubuntu-x64.tar.gz"]
      vulkan: ["llama-${tag}-bin-ubuntu-vulkan-x64.tar.gz"]
    windows-x64:
      cuda12: ["llama-${tag}-bin-win-cuda-12*-x64.zip", "cudart-llama-bin-win-cuda-12*-x64.zip"]
parameters:
  port: {default: 8080}
  model:                           # 可选：由用户选择的模型
    required: true                 # 未设置前显示"需要选择模型"
    pathFlag: "-m"                 # 本地文件使用的参数
    huggingfaceFlag: "-hf"         # Hugging Face 仓库 ID 使用的参数
    extensions: [".gguf"]
service:
  run:
    binary: llama-server           # 压缩包中的可执行文件
    args: [--host, "${host}", --port, "${port}", "${model}"]
  startupTimeout: 3600             # 秒，默认 300
```

- `binary` 指压缩包解压后的可执行文件（Windows 上自动加 `.exe`），无论嵌套多深 Flint 都能找到。`script` 和 `module` 仅用于 `python-uv`。
- `${model}` 必须单独作为一个参数，会展开为对应参数和模型；未设置模型时展开为空。用户可在服务设置中选择模型，或使用 `flint model <id> <路径或仓库>`。
- `scripts/pin-binary.py <id> --write` 为目录中的每个版本解析文件名模式，并在该版本下记录 `artifacts`（文件名、https 地址、大小、SHA-256）；`--latest` 添加上游最新版本；`--check` 校验登记值（CI 会运行）。
- 尚未在真实硬件上运行过的变体，列在目录的 `unverifiedVariants` 中。应用页面和 `flint catalog --json`（`availability.verified`）会标注它们。

## Node 应用（kind: node）

发布在 npm 上的应用（如 Playwright MCP）使用 `kind: node`：

```yaml
environment:
  mode: managed
  kind: node
  node: "26.15.0"                          # 登记在 registry/node.json
  packages: ["@playwright/mcp@${version}"]
  lockedAt: "2026-12-14T00:00:00Z"
install:
  - script: playwright                     # 包的 bin，依赖包的也可以
    args: [install, chromium]
service:
  protocol: mcp-http
  run:
    script: playwright-mcp
    args: [--host, "${host}", --port, "${port}"]
  healthPath: /mcp
```

- Flint 从 nodejs.org 下载该版本 Node.js，按 `registry/node.json` 校验 SHA-256（用 `scripts/pin-node.py <版本>` 更新），存放在 `runtimes/node/<版本>/`，所有 Node 应用共享。
- 安装时根据 `registry/<id>-<版本>.lock`（package-lock.json，各平台相同）运行 `npm ci --ignore-scripts`。包自带的安装脚本不会运行；应用需要的准备工作都写成可见的安装步骤。
- `script` 指已安装包 package.json 中的 bin，由 Flint 管理的 Node 运行，该 Node 也位于 `PATH` 最前面。
- `scripts/lock-recipe.py <id>` 使用 `npm install --package-lock-only --before lockedAt`（若 `<id>.json` 中的版本设置了自己的 `lockedAt`，则用它，与 python-uv 相同）生成锁文件；运行时请把配方指定版本的 Node 放在 `PATH` 最前面（CI 会这样做）。

## 从源码树运行的应用（environment.source）

有些应用只能在其代码仓库的检出目录中运行：它们按运行位置读取文件或提供文件夹。`python-uv` 配方可以指定发布压缩包：

```yaml
environment:
  mode: managed
  kind: python-uv
  python: "3.12"
  source:
    url: "https://github.com/owner/app/archive/refs/tags/v${version}.tar.gz"
  packages: ["app @ https://github.com/owner/app/archive/refs/tags/v${version}.tar.gz"]
  lockedAt: "2025-10-20T00:00:00Z"
```

- `scripts/lock-recipe.py <id>`（或 `flint recipe lock <id>`）为每个版本下载压缩包，并在 `<id>.json` 中该版本的 `source` 下登记地址、大小和 SHA-256；`--check` 会重新计算哈希。只允许已登记、对应具体版本的压缩包：不允许 git clone 或分支。
- Flint 下载压缩包，SHA-256 不符即拒绝，然后解压到 `runtimes/<id>/<version>+<variant>/source/`（去掉压缩包中唯一的顶层文件夹）。它与环境一样按版本区分、可切换，并随运行时一起删除。
- 依赖仍来自各平台的锁文件。锁文件中指向该压缩包地址的那一行改为从已校验的源码树安装，不会再次下载。不会运行上游的安装脚本。
- 服务和安装步骤在源码树中运行；参数和 `env` 中可用 `${sourceDir}` 指代它。请把源码树视为只读，并用应用自己的选项或环境变量，把可写文件（数据、缓存、设置）指向 `${dataDir}` 或 `${cacheDir}`。
- 较早的版本请把 `lockedAt` 设在其发布日期附近，使依赖与上游测试时一致。
- 没有发布标签的项目：在地址中使用 `${ref}`，并为目录中的每个版本提供可读、可排序的 `version`（提交日期，如 `2026.12.12`）、带短提交号的标签，以及 `ref`（完整的 40 位提交号）。压缩包按该提交和其 SHA-256 登记。
- 包列表中的 `-r <文件>` 从该版本的源码树读取依赖文件（用于直接从源码运行、而非作为包安装的应用；请在 `env` 中加上 `PYTHONPATH: "${sourceDir}"`）。

## 在线目录与分级

配方无需发布新版 Flint 也能到达用户。main 分支上 `registry/` 每次变化时，CI（`.github/workflows/pages.yml`）运行 `scripts/build-catalog-index.py`，把每个数据配方、目录条目和锁文件打包成一个 JSON 索引，用发布密钥签名（`tauri signer sign`），并发布到项目网站的 `catalog/v1/index.json`。另一个作业会像 Flint 一样下载并确认签名有效。

Flint 在启动时和每天一次获取索引，用 `src-tauri/tauri.conf.json` 中的公钥校验签名，拒绝比正在使用的更旧的索引（`serial` 是发布时间），并把每个条目与同 ID 的内置配方合并：以索引中的配方和条目为准，索引不再列出的内置版本仍然保留。任何一步失败都会继续使用当前目录。为保证索引只包含数据：

- 只能新增或更新数据配方；带有自身代码的配方（MinerU）永远不会被替换。
- 在线配方不能使用 `program` 步骤：只能运行其类型声明的内容（锁定的 Python 环境、按 SHA-256 锁定的压缩包，或在锁定的 Node 上安装的锁定 npm 包）。
- 在线配方使用的 Node 版本必须已在本机 Flint 的 `registry/node.json` 中锁定，否则跳过该配方。
- 索引中的 `minFlint` 让更旧的 Flint 继续使用现有目录。

每个目录条目都有 `tier`。`verified` 表示 `support` 中的每个平台都由 CI 每周测试（说明以 `ci-` 开头）或已在真实硬件上验证（`validated-`）；不满足时 `cargo test` 会报错。其他为 `community`，也是新配方的默认值。

`validated-` 平台需要在 `validations` 中有带日期的记录，每个已检查的版本一条：

```json
"validations": [
  {"platform": "macos-arm64", "release": "4.1.2", "date": "2026-10-29", "hardware": "Apple M5 Max / 128 GB"}
]
```

应用页面和 `flint catalog --json`（`checked`）会按用户所在平台说明每个版本的检查方式："每周在 CI 中测试"、"<日期> 在 <硬件> 上人工验证"，或在验证超过六个月、或针对其他版本时显示"近期未检查"。若已验证条目的最新版本在任一列出的平台上缺少近期验证，它会显示为社区，并用 `tierNote` 说明原因，直到重新验证。

## 检查清单

简要流程见[贡献指南](CONTRIBUTING.md)：`flint recipe init`、`flint recipe lock`、`flint recipe test`。


- `flint catalog --json` 能看到该应用包，`availability` 表明可在本机运行，`flint doctor` 显示将使用的变体。
- `cargo test -p flint-core` 通过：它会解析每个配方、与目录条目核对，并要求每个版本在每个 `support` 平台都有锁文件。
- 在 `support` 列出的每个平台上验证安装、启动、健康检查和一次真实请求，最好像 `.github/workflows/mineru.yml` 一样放进 CI，它还会输出实测大小，用于目录中的 `sizes`。

`flint add` 暂不接受 schema 0.3：受管环境目前只用于内置配方。自己的应用请使用 0.2（见[接入规范](COMMAND-CONTRACT.md)）。
