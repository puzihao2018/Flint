<div align="center">
  <img src="../../branding/app-icon.svg" width="104" alt="Flint logo" />
  <h1>Flint · 火石</h1>
  <p>点一下，让本地服务运行起来。</p>
  <p>A local service launcher with isolated installs and a macOS menu bar.</p>
</div>

[English](../EN/USER-GUIDE.md)

Flint 把命令行服务的安装、启动、端口配置和日志放到一个桌面应用里。首个内置配方是 MinerU；也可以添加已有的 HTTP API、MCP HTTP 服务或 Web App 启动命令。

**当前版本：0.1.19 alpha · macOS（Apple Silicon）、Windows x64、Linux x86-64。** 暂不提供 Intel Mac 版本。Flint 使用 Tauri 2、Rust、React 和 TypeScript，源码采用 [MIT](../../LICENSE)。

## 安装与使用

Flint 面向希望通过图形界面托管服务的用户。对于提供清单的项目，可以直接导入、按需安装依赖并启动，无需编写代码。macOS 版通过 DMG 安装，Windows 版提供安装程序，Linux 版提供 .deb 和 AppImage。

1. 从 [0.1.19 发布页](https://github.com/puzihao2018/Flint/releases/tag/v0.1.19)下载 Flint，SHA-256 校验文件也在其中。macOS 上打开 [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.19/Flint-0.1.19-macOS-arm64.dmg)，将 Flint 拖入「应用程序」。Windows 和 Linux 见[下文](#windows-与-linux)。
2. 打开 Flint。首次打开时会推荐三个适合你电脑的工具，点击其中一个的 **安装**；或在「应用市场 → MinerU」点击 **安装**（应用有多个版本时默认选择最新版本，可在 **选择 Release** 中更换）。Flint 会添加服务并立即开始安装，服务页显示进度和剩余步骤。首次部署需要网络下载 Python、依赖和模型，耗时和磁盘占用取决于配置。
3. 点击 **启动服务**，等待检查通过后即可使用：服务页的 **如何使用** 提供可复制的示例（`curl` 命令、兼容 OpenAI 的 Base URL 或 MCP 客户端配置），**打开…** 可打开它的网页或 API 文档。
4. 改端口时先停止服务，修改并保存，再启动。

首发安装包使用 **ad-hoc 签名，尚未经过 Apple Developer ID 公证**，macOS 可能阻止首次打开。这不是 App Store 安装包；请核对来源和 Release 提供的 SHA-256。Apple 公证的发布步骤见[macOS 发布指南](MACOS-RELEASE.md)。

应用声明最低 macOS 13；真实安装与解析验证来自 Apple Silicon 开发机，尚未覆盖所有 macOS 版本、芯片及内存容量。

### Windows 与 Linux

从 0.1.15 起，每个 GitHub Release 都会同时提供 Windows 和 Linux 版本。它们和 Mac 版一样可以运行 `launcher.yaml` 描述的自定义服务，内置的 MinerU 配方（两个版本）也可以安装。在这些系统上 MinerU 使用 ONNX Runtime 而不是 PyTorch：Windows 上用 DirectML，Linux 上用 CPU 或 WebGPU。CI 每周在 Windows 和 Ubuntu 上安装每个版本，并用 flash 档位解析测试 PDF；standard 和 basic 档位、真实文档和 GPU 加速尚未在这些系统上验证。Linux 上的 MinerU 需要 glibc 2.34 或更新版本（Ubuntu 22.04、Debian 12、Fedora 35 及以上）。

- **Windows 10/11（x64）：** `Flint-<版本>-windows-x64-setup.exe` 为当前用户安装，不需要管理员权限。安装包暂未代码签名，SmartScreen 可能提示风险，选择「更多信息 → 仍要运行」。缺少 WebView2 时会自动安装。
- **Linux（x86-64）：** `Flint-<版本>-linux-amd64.AppImage` 无需安装（`chmod +x` 后打开）。Debian 和 Ubuntu 可通过 apt（见[更新](#更新)或 README）或 `Flint-<版本>-linux-amd64.deb` 安装，都会添加菜单项并把 `flint` 放到 PATH。托盘图标需要桌面环境支持托盘，例如 KDE，或安装了 AppIndicator 扩展的 GNOME；没有托盘时，关闭窗口后 Flint 继续运行，再次打开 Flint 即可回到窗口。

两者都包含 `flint` [命令行](CLI.md)。

### 后台运行

关闭主窗口后只保留菜单栏图标，Dock 图标隐藏，服务继续运行。点击菜单栏可打开快捷面板，再打开主窗口时恢复 Dock 图标。「停止服务并退出」会停止 Flint 启动的服务；在 macOS 和 Linux 上，注销或关机时也会这样停止。

如果希望登录后 Flint 就已就绪，在「设置与存储」中打开「登录系统时在后台启动 Flint」。之后 Flint 会在菜单栏或托盘中启动，不打开窗口。它会在系统中登记一个登录项：macOS 上是 LaunchAgent，Windows 上是“运行”启动项，Linux 上是 XDG 自启动项（`~/.config/autostart/Flint.desktop`）。使用 AppImage 时，打开这个设置后请不要移动该文件。

如果希望某个服务随 Flint 一起启动，在服务页面勾选「随 Flint 启动」，或运行 `flint auto-start <id> on`。无论是否在登录时打开，Flint 每次启动都会启动这些服务，`flint serve` 也一样。某个服务无法启动（例如端口被占用）时会显示原因，其他服务照常启动。如果上次 Flint 没来得及停止某个服务，只有在旧进程已结束且端口空闲时才会清除中断记录并启动它，否则会等你确认。

如果运行中的服务自行停止，Flint 会重新启动它（「意外停止时自动重启」，应用市场中的工具默认开启，自己的应用默认关闭）。每次等待的时间会逐渐加长，短时间内反复失败时会停止重试并显示最后的错误。服务运行期间，Flint 每隔几秒检查一次；如果检查持续失败，会显示「检查未通过」以及检查看到的情况。

想一次启动所有服务，可以使用「全部启动」（服务列表上方、快捷面板或托盘菜单中的播放按钮），或运行 `flint start --all`。它会启动所有已安装的服务，被其他服务使用的服务（例如 Open WebUI 背后的 llama.cpp 服务器）会先启动。在服务页面取消勾选「包含在“全部启动”中」即可不让它参与。「全部停止」会停止所有正在运行的服务。

### 更新

Flint 启动后不久以及每天两次检查 GitHub Release。发布新版本后，侧栏、菜单栏面板和「设置与存储 → 更新」会出现「更新到 …」。点击一次即下载更新、校验签名、安装、停止 Flint 启动的服务并重启 Flint；有服务在运行时会先确认。关闭「自动检查更新」后只在手动点击时检查。草稿 Release 不会被推送。应用内更新出现之前的版本（0.1.13 及更早）需要手动替换一次。

在 Debian 和 Ubuntu 上，Flint 改由 apt 从 Flint 的签名 apt 软件源更新：新版本通过 `sudo apt upgrade` 或系统的“软件更新器”送达，Flint 不显示更新按钮。有新版本时，「设置与存储 → 更新」会显示安装命令（`sudo apt update && sudo apt install --only-upgrade flint`），`flint doctor` 会报告安装方式。从 0.1.19 起，.deb 会自行添加这个软件源（`/etc/apt/sources.list.d/flint.sources` 及 `/usr/share/keyrings/` 中的公钥），卸载软件包时一并移除。不通过 .deb 添加：

```sh
sudo wget -qO /usr/share/keyrings/flint-archive-keyring.gpg https://puzihao2018.github.io/Flint/apt/flint.gpg
printf 'Types: deb\nURIs: https://puzihao2018.github.io/Flint/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/flint-archive-keyring.gpg\n' | sudo tee /etc/apt/sources.list.d/flint.sources >/dev/null
sudo apt update && sudo apt install flint
```

### 应用目录

新的应用和应用的新版本无需更新 Flint 即可出现。Flint 在启动时和每天一次从项目网站下载在线目录，用签署 Flint 自身更新的同一把密钥校验签名后才使用。离线、下载失败或签名校验失败时，Flint 继续使用现有目录（上次校验通过的在线目录，或 Flint 内置目录），并在 **设置与存储 → 应用目录** 中说明原因；在那里 **立即检查目录** 可手动检查，取消 **每天检查在线目录** 可关闭检查。每个应用的页面会标明它是 **已验证**（在它列出的每个平台上每周由 CI 测试，或近期经过人工验证）还是 **社区**、来自哪个目录，以及最新版本在你的平台上的检查方式："每周在 CI 中测试"、"<日期> 在 <硬件> 上人工验证"，或"近期未检查"（人工验证超过六个月或针对其他版本，不再计入已验证）。命令行：`flint catalog --refresh`、`flint catalog-online on|off`。

### 界面语言

在「设置与存储 → 语言」选择跟随系统、简体中文或 English。切换立即应用到主窗口和菜单栏，并保存到数据目录下的 `preferences.json`。中文系统使用简体中文，其他系统语言回退到 English。服务名称、命令和原始日志保持原样。新增语言说明见 [本地化维护](LOCALIZATION.md)。

### 浅色与深色

在「设置与存储 → 外观」选择跟随系统、浅色或深色。主窗口、快捷面板和标题栏立即随之变化，选择保存在 `preferences.json` 中。

### 出错时

对于最常见的安装和启动失败，服务会说明发生了什么、该怎么做，并提供**重试**按钮：无法连接网络、下载中断、磁盘已满（附有指向**运行时**中各版本占用空间的链接）、缺少系统库（给出库名和安装命令，例如 `sudo apt install libgl1`）。重试会从中断处继续：已完成的软件包、压缩包和模型下载都会保留。端口被占用时会提供**改用端口 N 并启动**。

要报告问题，请使用**设置与存储 → 报告问题**：**复制诊断信息**（或**保存为文件**，或运行 `flint doctor --bundle`）会生成一份包含版本、硬件检查、各服务状态和最近日志的报告，密钥和个人目录已隐藏；**在 GitHub 上报告问题**会打开要求附上它的问题表单。

应用市场中的应用安装失败时，它页面上的**报告安装失败**会复制诊断信息，并打开 GitHub 上已填好应用和版本的「工具安装失败」表单，把诊断信息粘贴进去即可。没有想要的工具？应用市场末尾（或搜索无结果时）的**请求添加工具**会打开一个简短表单，填写工具名称、官方地址、启动方式和许可证。

### 删除服务

在服务详情页点击「删除服务」，可分别勾选卸载独立环境、删除此版本的模型，以及清理服务数据/日志/专用缓存；均不勾选则只移除登记。运行或安装中的服务会先自动停止。面板显示所选内容的文件大小和路径，实际释放空间可能受共享文件或磁盘快照影响。选中文件直接删除，不进入废纸篓；失败时保留登记以供重试。另一版本的 MinerU、共享 Python、下载缓存不会删除；自定义服务只清理 Flint 管理的实例数据，不删除外部项目目录。存在旧进程中断记录时仍需先确认并清除。

### MinerU 版本

| Release | API | 使用条件 |
|---|---|---|
| 4.0.12 | `/v1/uploads`、`/v1/parse/jobs`、ZIP 结果 | 已验证 llm-for-zotero 3.9.15 的本地解析流程 |
| 4.1.2 | `/v1/tasks` | 客户端必须支持新的 Tasks API |

要更换服务的版本，在服务页的**版本**中选择并确认即可。Flint 会停止服务，按需安装该版本，再启动并检查；端口、设置和服务地址保持不变。如果新版本未通过检查，Flint 会自动切换回原版本并说明原因。原版本仍保留安装，因此**切换回**很快。MinerU 4.0 与 4.1 使用各自的数据文件夹：在两者之间切换时，当前文件夹会被保留，切换回来时恢复。内置应用有新版本时，服务会显示**有可用更新**（侧栏和托盘菜单中也会显示）。**查看并更新**会列出发布说明，并在接口变化时提醒（如 MinerU 4.0 到 4.1）；更新就是切换版本，因此同样会自动回滚。在服务页的**新版本**中可选择**提醒我**（默认）、**自动安装补丁更新**（在 Flint 启动时安装）或**不提醒**。目前新版本随 Flint 更新一起提供。**设置与存储 → 运行时**列出每个已安装的版本，以及大小、使用它的服务和最近使用时间。服务页**版本**下方的**管理已安装的版本**按应用显示同样的信息：每个版本的大小（含模型），以及是此服务在用、其他服务在用，还是只为切换回去而保留。**删除**会移除该版本及只有它使用的模型，并显示释放的空间；删除为切换回去保留的版本后，切换回去需要重新下载；删除为该版本保存的服务数据前 Flint 会先询问。仍有服务指向的版本，需要先切换或删除该服务；如果是另一个已停止的服务（例如旧的“MinerU 4.0.12”），**删除版本和服务**可一步完成。**删除未使用的运行时**可释放所有无服务使用的版本的空间，**修复**会按依赖锁重新安装。要同时运行两个版本，请使用**并行运行其他版本**，它会另建一个使用自己端口的服务。每个版本有独立的环境和模型目录。以 Flint 显示的服务地址为准；端口不是固定的 8000 或 8001。MinerU 这里提供的是 **HTTP API**，不是 MCP server。Flint 当前配方没有为此本地 API 设置密钥。

macOS 受管 MinerU 默认使用串行权重加载，避开已观察到的模型冷启动锁等待。已验证的档位和模型源是 **standard + Hugging Face**；其他组合不能视为同等验证。

## 自己的服务

在「添加服务」填写名称、已有项目目录、前台启动命令、端口与健康检查路径，例如：

```sh
/path/to/uv run --frozen --no-sync myserver --host 127.0.0.1 --port ${port}
```

`${port}` 会替换为界面中的端口。程序本身需要支持该参数。Flint 通过中断信号停止服务，无需另写 stop command。不要使用 `nohup`、`&` 或自行 daemonize。

也可导入 [`launcher.yaml` 0.2](../../examples/node-webapp/launcher.yaml)，支持应用 ID/版本、结构化参数与环境变量、显式安装步骤；0.1 清单继续兼容。导入和保存不执行代码，有安装步骤时点击「安装项目依赖」，全部成功后才能启动。自定义服务使用已有项目目录，项目内的 node_modules/.venv 不由 Flint 卸载。

开发者参考：[接入规范](COMMAND-CONTRACT.md) · [给 AI 的任务说明](AI-INTEGRATION.md) · [JSON Schema](../../schema/launcher.schema.json) · [Node 示例](NODE-EXAMPLE.md) · [Python/uv 示例](PYTHON-EXAMPLE.md)。`npm run manifest:check -- /path/to/launcher.yaml` 可只校验清单。MCP 支持范围为 Streamable HTTP 初始化探测，暂不支持 stdio、旧式 SSE 或带鉴权的探测配置。

## 开发

macOS 需要 Xcode Command Line Tools，Windows 和 Linux 需要 [Tauri 依赖](https://v2.tauri.app/start/prerequisites/)；另需 Python 3.9+、Node.js 20.19+（建议 `nvm use` 使用 Node 24）和 rustup。仓库通过 `rust-toolchain.toml` 固定 Rust 版本。

```sh
npm ci
npm run desktop      # 下载并校验 uv，然后启动开发窗口
npm test             # 运行本地化检查和串行 Rust 测试
npm run release:mac  # 构建 .app，打包 DMG / ZIP 和校验文件
npm run release:desktop  # Windows 或 Linux：构建安装程序或 AppImage/.deb
```

打包产物位于 `release/<版本>/`，不会提交到 Git。`uv` 从官方固定 Release 下载，并验证压缩包及二进制 SHA-256；不要求用户预先安装 Python 或 uv，不向源码仓库提交 uv 二进制。`Cargo.lock`、`package-lock.json` 和各 MinerU 依赖锁随源码提交。

开发测试请使用独立目录，例如 `FLINT_DATA_DIR=/tmp/flint-dev npm run desktop`。安装版运行时不要让第二个实例或 headless 验证器写同一个数据目录；不同开发数据目录仍共享同一应用标识的单实例限制。

## 目录

| 位置 | 内容 |
|---|---|
| `src/` | 主窗口、菜单栏快捷面板与共享样式 |
| `crates/flint-platform/` | 所有 macOS、Linux、Windows 相关代码：数据目录、进程树、端口归属、shell 与 PATH 查找 |
| `crates/flint-core/` | 不依赖界面的引擎：服务生命周期、受管安装、健康检查、清单导入，以及无界面工具 `flint-manifest` / `flint-verify` |
| `src-tauri/` | 桌面外壳：菜单栏、窗口、偏好设置，以及转发到 flint-core 的 Tauri 命令 |
| `registry/` | 已适配 MinerU Release 元数据和依赖锁 |
| `scripts/` | 构建资源准备、许可证清单和 macOS 打包 |
| `examples/` | 可导入的示例服务 |
| `.github/` | CI、Release 草稿和问题模板 |
| `docs/` | 命令规范、Release 配方、发布说明与验证范围 |

macOS 数据目录为 `~/Library/Application Support/local.flint.services/`。应用、模型、配置、缓存和日志保存在这里，替换应用程序不会删除这些内容。详情见[架构与数据](ARCHITECTURE.md)。

## 当前支持范围

已包含：内置 MinerU 多版本安装、隔离环境、启停与端口、HTTP/MCP HTTP 健康检查、自定义命令、日志、菜单栏控制。应用市场目前是随包维护的配方列表。

尚不支持开机启动、自动重启、多服务编排、任意 GitHub Release 自动安装。

[验证范围](VALIDATION.md) · [发布记录](CHANGELOG.md) · [贡献指南](CONTRIBUTING.md) · [第三方声明](THIRD-PARTY-NOTICES.md)
