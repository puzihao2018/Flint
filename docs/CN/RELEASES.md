# Flint Release 安装约定（0.1.3）

[English](../EN/RELEASES.md)

应用身份 recipe 与上游发布版本 version 分开记录。应用市场以 releases 数组展示可安装版本，而不是只提供一个 latest。服务指向一个运行时，可以切换到其他版本（`flint switch`，或服务页的“版本”），同时保留 ID、端口、设置和数据。从应用市场添加版本会另建一个并行运行的服务。安装操作始终使用服务记录的精确版本。

## 当前实现

- 每个内置应用包是 `registry/` 下的一个文件（如 registry/mineru.json），包含 ID、名称、英文描述、上游地址、协议和 `categories`（documents、llm、speech、image、search、browser、data、developer），并在 `crates/flint-core/src/engine/recipes/` 中有对应配方、登记在 `recipes::all()`。`flint catalog --json` 和 socket 的 `catalog` 方法返回全部应用包，每个版本列出已登记的服务。
- `support` 列出应用包支持的平台（`macos-arm64`、`linux-x64`、`windows-x64` 等），`requires.glibc` 可指定 Linux 上的最低 glibc 版本，`requires.macos` 可指定最低 macOS 版本。目录据此和硬件探测结果附加 `availability`（`available`、将安装的运行时 `variant`，以及无法运行时的原因 `reason`）。无法在本机运行的应用包仍会显示，但不能安装。应用包页面还会显示可选字段：`license`、`licenseUrl`、`exposes`（`http-api`、`mcp`、`web-ui`）、各版本的 `sizes`（CI 按平台实测的占用空间：`environment` 字节数，以及按模式的 `models` 字节数，或无模式应用安装步骤下载的 `downloads` 字节数；仅适用于某个运行时变体时注明 `variant`，或用 `<平台>+<变体>` 作为键记录某个构建，例如 `linux-x64+cuda13`；目录会为每个版本附加 `size`，即本机将安装的构建的大小，`flint versions` 则为每个构建附加 `bytes`；页面只在有实测数据时显示「约 X」，不做估算；mineru.yml 会输出 `MEASURED` 行用于更新）和 `icon`（`data:image/` URI；没有时显示首字母）。
- registry/mineru.json 的 releases：version、label、python、api、releaseUrl、notes 和 `dataCompat`。
- `change` 说明版本相对上一个版本的变化：`patch`、`minor` 或 `breaking`（调用方可能需要修改；MinerU 4.1.2 相对 4.0.12 为 `breaking`）。未声明时按 `minor` 处理。除非服务的 `updatePolicy` 为 `off`，服务视图会带有 `update`（最新版本的 `version`、途经版本中最重的 `change`，以及含发布说明的每个 `releases` 条目）。`auto-patch` 会在宿主启动时安装仅含补丁的更新（`Engine::apply_auto_updates`，在自动启动服务之前）。版本信息来自 `ReleaseSource`；目前是 Flint 内置的目录，以后可以换成远程索引。
- 某个版本需要比应用包更新的系统时，可以单独声明 `requires`（`{"macos": "14.0"}` 或 `{"glibc": "2.35"}`）。在低于要求的机器上，目录和版本列表仍会显示该版本，但置灰并注明原因（JSON 中为 `unavailable`：`release_macos_too_old` / `release_glibc_too_old`）；它不会成为默认版本，也不会作为更新提供，添加或切换到它时会以同样的消息拒绝。较早的版本仍可使用。MinerU 4.4.6 需要 macOS 14（其 DocVortex 依赖只提供 macOS 14 的安装包）。
- `dataCompat` 是版本的数据兼容组。服务在同组版本之间切换时沿用同一个数据文件夹；未声明的版本属于应用包的默认组。跨组切换时，当前数据文件夹会保存为 `instances/<id>/data@<组>`，并恢复目标组之前保存的文件夹（没有则从空文件夹开始），因此切换回去或回滚时旧数据完好无损。MinerU 4.0.12 属于 `4.0` 组，4.1.2 属于 `4.1` 组。
- 配方中的 `dataUpgrades`（`{"<组>": ["<旧组>", ...]}`）表示某个组会单向升级旧组的数据，例如数据库迁移（Open WebUI 0.14.3 属于组 `0.14.2`，会升级 0.14.0 所在的 `default` 组）。首次切换到该组时会复制数据文件夹，而不是从空数据开始；原数据原样保留给旧版本。检查失败自动回滚时会放回原数据并删除升级到一半的副本；以后切换回去时，看到的是升级前的数据。切换之后所做的更改只留在新组。这类切换或更新需要 `allowDataCopy`（CLI 中为 `--allow-data-copy`，应用会先询问），auto-patch 也从不自动应用。`flint versions` 用 `copiesData` 标记它，用 `olderData` 标记回去的方向。Flint 0.1.19 及更早版本遇到不认识的配方字段会拒绝该配方，因此会跳过在线目录里的这类配方，继续使用内置配方。
- 每个支持的 Release 都有独立的 Python 3.12 依赖锁，覆盖 macOS arm64、Linux x64 和 Windows x64（`registry/mineru[-<版本>]-<平台>.lock`）；4.0.12 与 4.1.2 分别锁定全部依赖，不能只替换主包版本。Linux 和 Windows 的锁由 `uv pip compile mineru==<版本> --python-version 3.12 --python-platform <平台>` 生成，并以 macOS 锁作为约束（平台为 `x86_64-manylinux_2_34` 和 `x86_64-pc-windows-msvc`）；`.github/workflows/mineru.yml` 每周安装并实际调用验证。
- 每个版本安装到一个运行时 `runtimes/<应用包>/<版本>+<变体>/`，其中保存环境、requirements.lock 和 runtime.json（版本、变体、锁文件哈希、安装与最近使用时间）。MinerU 在 macOS 使用 `metal` 变体，Windows 使用 `directml`，Linux 使用 `cpu`。实例 ID、数据目录和模型目录隔离，模型保留原路径。
- Flint 0.1.15 及更早版本安装在 `apps/<应用包>/<版本>/` 的环境，会在新版 Flint 首次启动时移入运行时目录。这只是重命名，不会重新下载，模型也不移动。上次退出时仍在运行的服务会保留原目录，下次启动再迁移。Flint 通过运行时自带的 Python 调用其命令行入口，因此移动后的环境照常可用。
- 新服务优先使用配方默认端口，被占用时使用下一个空闲端口；此后端口冲突会报错并建议一个空闲端口，不会默默换端口。服务切换版本后保留 ID 和名称，因此 ID 和名称都不含版本：第一个 Docling Serve 服务是 `docling`（“Docling Serve”），第二个是 `docling-2`（“Docling Serve 2”）。旧版 Flint 添加的服务保留原有 ID 和名称。
- 切换会停止服务，按需安装目标运行时（其他正在运行的服务使用的运行时直接复用，不会重写），把服务指向它，再启动并等待健康和 API 检查。失败时恢复原运行时和数据文件夹，原本在运行的服务会重新启动；服务视图的 `switch` 字段（`from`、`to`、`state`：switching、switched、rolled_back 或 failed，`verified`、`freshData`、`error`）记录结果。配置中的 `previousRuntime` 记住切换前的版本。切换从不删除旧运行时。
- 运行时可单独管理：`flint runtime get|update|repair|rm`，以及设置中的“运行时”卡片。runtime.json 记录安装时依赖锁（或固定压缩包）的摘要，Flint 更新为同一版本带来更新的锁时，`upToDate` 变为 false。修复和更新会删除环境并重新安装；使用该运行时的服务运行时，这些操作和删除都会被拒绝，运行时被修改期间，服务也不能启动或安装（`runtime_busy`）。运行时操作的日志在 `runtimes/<应用包>/<版本>+<变体>/flint/service.log`。
- 运行中不能改配置；编辑不能改变服务版本，切换可以。健康检查校验实际 version、API 特征和 model ID。
- 旧 services.json 没有 version 的 MinerU 实例按 4.1.2 兼容读取，并保留安装状态、配置及端口。

## 增加一个适配 Release

1. 确认上游官方 Release/tag 与包版本对应关系，在 releases 登记准确版本和协议差异。
2. 使用配方的 Python 与目标平台生成依赖锁；独立安装，检查系统依赖和命令参数。
3. 在安装器的嵌入锁映射中添加该版本；如启动命令、模型或 API 不同，添加对应适配。不能将所有版本视为相同 API。
4. 验证安装、取消/恢复、启动、端口、停止、真实文件解析，以及至少一个目标客户端的协议。通过后才加入随包发布的支持列表。

本版是“经过适配的多个 Release 可选安装”。尚未实现任意 GitHub 仓库 Release 的自动发现、远程配方更新、二进制资产下载及跨平台自动适配。未知版本会被拒绝；不会自动降级或用其他版本冒充。

## MinerU 兼容性

4.0.12 对外保留 /v1/uploads、/v1/parse/jobs 和 ZIP 文件结果，适配 llm-for-zotero 3.9.15。4.1.2 使用新版 /v1/tasks 协议。两者都仍叫 v1，不代表请求格式兼容。端口与 API Key 不会解决协议不兼容。

验证脚本：scripts/verify-mineru-4.0.py 与 scripts/verify-mineru.py。均仅向指定本地服务提交明确传入的测试文件，不遍历用户文献库。
