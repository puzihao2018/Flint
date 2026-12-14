# Flint Release 安装约定（0.1.3）

[English](../EN/RELEASES.md)

应用身份 recipe 与上游发布版本 version 分开记录。应用市场以 releases 数组展示可安装版本，而不是只提供一个 latest。选择已有版本返回既有服务；选择新版本创建独立服务实例。安装操作始终使用实例记录的精确版本。

## 当前实现

- 每个内置应用包是 `registry/` 下的一个文件（如 registry/mineru.json），包含 ID、名称、英文描述、上游地址、协议和 `categories`（documents、llm、speech、image、search、browser、data、developer），并在 `crates/flint-core/src/engine/recipes/` 中有对应配方、登记在 `recipes::all()`。`flint catalog --json` 和 socket 的 `catalog` 方法返回全部应用包，每个版本列出已登记的服务。
- `support` 列出应用包支持的平台（`macos-arm64`、`linux-x64`、`windows-x64` 等），`requires.glibc` 可指定 Linux 上的最低 glibc 版本，`requires.macos` 可指定最低 macOS 版本。目录据此和硬件探测结果附加 `availability`（`available`、将安装的运行时 `variant`，以及无法运行时的原因 `reason`）。无法在本机运行的应用包仍会显示，但不能安装。应用包页面还会显示可选字段：`license`、`licenseUrl`、`exposes`（`http-api`、`mcp`、`web-ui`）、各版本的 `sizes`（CI 按平台实测的占用空间：`environment` 字节数，以及按模式的 `models` 字节数，或无模式应用安装步骤下载的 `downloads` 字节数；仅适用于某个运行时变体时注明 `variant`；页面只在有实测数据时显示「约 X」，不做估算；mineru.yml 会输出 `MEASURED` 行用于更新）和 `icon`（`data:image/` URI；没有时显示首字母）。
- registry/mineru.json 的 releases：version、label、python、api、releaseUrl、notes。
- 每个支持的 Release 都有独立的 Python 3.12 依赖锁，覆盖 macOS arm64、Linux x64 和 Windows x64（`registry/mineru[-<版本>]-<平台>.lock`）；4.0.12 与 4.1.2 分别锁定全部依赖，不能只替换主包版本。Linux 和 Windows 的锁由 `uv pip compile mineru==<版本> --python-version 3.12 --python-platform <平台>` 生成，并以 macOS 锁作为约束（平台为 `x86_64-manylinux_2_34` 和 `x86_64-pc-windows-msvc`）；`.github/workflows/mineru.yml` 每周安装并实际调用验证。
- 每个版本安装到一个运行时 `runtimes/<应用包>/<版本>+<变体>/`，其中保存环境、requirements.lock 和 runtime.json（版本、变体、锁文件哈希、安装与最近使用时间）。MinerU 在 macOS 使用 `metal` 变体，Windows 使用 `directml`，Linux 使用 `cpu`。实例 ID、数据目录和模型目录隔离，模型保留原路径。
- Flint 0.1.15 及更早版本安装在 `apps/<应用包>/<版本>/` 的环境，会在新版 Flint 首次启动时移入运行时目录。这只是重命名，不会重新下载，模型也不移动。上次退出时仍在运行的服务会保留原目录，下次启动再迁移。Flint 通过运行时自带的 Python 调用其命令行入口，因此移动后的环境照常可用。
- 同一应用每个版本一个实例；多个版本可以分别启停。创建新实例时选择未使用端口，此后冲突报错，不会默默换端口。
- 运行中不能改配置，版本不能原地覆盖，健康检查校验实际 version、API 特征和 model ID。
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
