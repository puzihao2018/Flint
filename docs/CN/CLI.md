# 命令行与 Agent 接入

[English](../EN/CLI.md)

`flint` 命令操作的就是你在应用里看到的那个 Flint。脚本和编程 Agent 可以用它启动服务、等待健康检查通过、读取日志、停止服务，全程不需要图形界面。所有命令都支持 `--json`，输出机器可读的结果。

同一时间只有一个进程管理一个数据目录：Flint 应用，或者在没有桌面的机器上运行的 `flint serve`。`flint` 与这个进程通信，所以应用和命令行看到的状态始终一致。应用打开时如果 `flint serve` 已在管理该目录，应用会连接到它（此时退出应用不会停止这些服务），并在 `flint serve` 退出后接管；反过来，`flint serve` 会等待，并在应用退出后接管。

## `flint` 在哪里

应用把 `flint` 安装在自身旁边。要加入 PATH，请使用 **设置 → 命令行 → 安装命令行工具**（不需要管理员权限）。在 macOS 和 Linux 上，若你可以写入 `/usr/local/bin`，会把 `flint` 链接到那里，否则链接到 `~/.local/bin`，并在需要时把它加入 shell 配置文件（`~/.zprofile`、`~/.bash_profile` 或 `~/.profile`）。在 Windows 上会把安装目录加入你的用户 `Path`。之后请打开新的终端窗口。`flint doctor` 会显示 `flint` 是否在 PATH 中。

- **macOS：** `/Applications/Flint.app/Contents/MacOS/flint`。
- **Windows：** `%LOCALAPPDATA%\Flint\flint.exe`（安装目录）。
- **Linux：** 使用 .deb 或 apt 安装时为 `/usr/bin/flint`；使用 AppImage 时请从源码构建（`cargo install --path crates/flint-cli`）。

## 命令

| 命令 | 作用 |
|---|---|
| `flint` 或 `flint status` | 列出服务及其状态、端口和地址 |
| `flint get <id>` | 显示一个服务的完整信息，包括使用方式：可打开的页面和可复制的示例（`--json` 中的 `usage`） |
| `flint start <id>` | 启动并等待健康检查通过 |
| `flint stop <id>` | 停止并等待进程退出 |
| `flint install <id>` | 执行安装步骤并等待完成 |
| `flint logs <id> [-f]` | 输出最近的日志，或持续跟踪 |
| `flint add <launcher.yaml>` | 从清单登记应用；启动前不会执行任何命令 |
| `flint catalog [--refresh]` | 列出应用包、各版本及已登记的服务。每个包标明 `tier`（`verified`：每周在列出的每个平台上测试；`community`）和 `source`（`bundled` 内置，或 `online` 在线并带 `indexSerial`）。`--refresh` 先检查是否有更新的已签名在线目录，获取失败时以退出码 1 报告原因。Flint 未运行时也可用 |
| `flint catalog-online [on\|off]` | 显示目录来源（正在使用的在线目录 `serial`、`checkedAt`、上次的 `error`、来自在线目录的包以及被 `skipped` 的包），或开启/关闭每日在线检查。关闭后仍保留正在使用的在线目录 |
| `flint doctor` | 描述本机：系统、CPU 架构、glibc、内存、显卡及显存、可用的 GPU 接口（Metal、CUDA、DirectML、Vulkan、ROCm）、Flint 可安装的运行时变体，以及各内置应用包使用的变体；Flint 未运行时也可用 |
| `flint doctor --bundle [文件]` | 生成可附在 GitHub 问题中的诊断报告：版本、本机检查、每个服务的状态和最近错误、运行时、目录状态，以及每个服务最近 150 行日志。密钥（生成的密钥、名为 key/token/secret/password 的键和参数的值、常见令牌格式、URL 中的凭据）和个人目录会被隐藏。默认文件为当前目录下的 `flint-diagnostics-<时间>.txt` |
| `flint runtime ls` | 列出已安装的运行时（每个应用包、版本和硬件变体一个），含大小、路径、使用它的服务、最近使用时间和 `upToDate`（本版 Flint 带有更新的依赖锁时为 false） |
| `flint runtime get <应用包> <版本>[+<变体>]` | 提前安装运行时，例如在切换前。会等待完成；已安装且为最新的运行时保持不变 |
| `flint runtime update [<运行时>]` | 重新安装用旧依赖锁安装的运行时：指定一个（`mineru/4.1.2+metal`）或全部过期的 |
| `flint runtime repair <运行时>` | 删除运行时的环境，再按依赖锁重新安装 |
| `flint runtime rm <运行时> [--data] [--services]` / `--unused` | 删除没有服务在用的运行时（或全部此类运行时），连同只有该版本使用的模型。仅为“切换回去”保留的版本也可以删除（切换回去时会重新下载）。`--data` 同时删除为该版本数据格式保存的服务数据。`--services` 同时删除运行该版本且已停止的服务（加 `--data` 时连同其数据）。除此之外服务数据和下载缓存都会保留；仍有服务指向的运行时会被拒绝（`runtime_in_use`，并列出这些服务）。`flint runtime ls` 和 `flint versions <id>` 显示含模型的大小以及谁在使用每个版本。Flint 从不自动删除 |
| `flint add-release <应用包> <版本>` | 把内置版本登记为一个新服务，例如 `flint add-release mineru 4.1.2`。要更换已有服务的版本，请用 `flint switch` |
| `flint update [<id>] [--check] [--allow-breaking] [--allow-data-copy]` | 把内置服务更新到最新版本。`--check` 只列出可用更新（`version`、`update.change` 为 patch/minor/breaking，以及发布说明）。不指定 id 时更新所有策略不是 `off` 的服务；指定时只更新该服务。更新就是切换版本，因此同样会自动回滚。会改变接口的更新（`breaking`，如 MinerU 4.0 到 4.1）需要加 `--allow-breaking`，否则会被拒绝（`update_breaking`）。会单向升级数据副本的更新（`update.copiesData`）需要加 `--allow-data-copy`，否则会被拒绝（`switch_copies_data`），也从不自动安装 |
| `flint update-policy <id> notify\|auto-patch\|off` | 设置内置服务对新版本的处理：显示“有可用更新”（默认）、在 Flint 启动时自动安装仅含补丁的更新，或不提醒 |
| `flint versions <id>` | 列出内置服务可切换的版本：当前、上一个、已安装（无需下载），以及是否沿用数据文件夹、为单向升级复制数据（`copiesData`），或回到这类升级之前的数据（`olderData`） |
| `flint switch <id> <版本>[+<变体>] [--allow-data-copy]` | 把内置服务切换到另一个版本，保留 ID、端口、设置和数据，例如 `flint switch mineru 4.0.12`。会先停止服务，按需安装该版本，再启动并等待健康检查；任何一步失败，Flint 会自动切换回原版本，命令以退出码 1 返回原因（`switch_rolled_back`）。原本停止的服务会为检查而启动，检查后再停止。会单向升级数据副本的版本（如从 Open WebUI 0.14.0 到 0.14.3）需要加 `--allow-data-copy`（否则返回 `switch_copies_data`）：当前版本保留原数据，因此切换回去和自动回滚都是安全的，但切换后所做的更改不会带回旧版本 |
| `flint remove <id>` | 取消登记（运行中会先停止）。加 `--delete-data`、`--delete-environment` 或 `--delete-models` 同时删除文件 |
| `flint acknowledge <id>` | 清除 Flint 在服务运行时退出留下的记录 |
| `flint model <id> <路径或仓库>` | 选择内置服务加载的模型（llama.cpp）：`.gguf` 文件的绝对路径或 Hugging Face 仓库 ID；`--clear` 清除 |
| `flint port <id> <端口>` | 把已停止的服务改到另一个端口。端口被占用导致启动失败时，错误中会带有一个空闲的 `suggestedPort`（`--json` 输出中位于 `error.params`） |
| `flint mcp-config <id>` | 输出可直接粘贴的 MCP 客户端配置（含服务地址的 `mcpServers`） |
| `flint agent-guide` | 输出给编程智能体的简短指南（查找、安装、启动和调用工具；每个错误代码的含义），由当前命令集生成。同样的内容见 [AGENT-GUIDE.md](../EN/AGENT-GUIDE.md)，可直接保存为技能文件 |
| `flint connect <id> <other>` | 让一个服务使用另一个服务，例如 `flint connect open-webui llama-cpp`（有多种可用时加 `--uses <what>`，`--off` 断开）。下次启动起生效，每次启动都会读取另一个服务的当前地址 |
| `flint option <id> <name> on\|off` | 修改内置服务的某项设置（`flint catalog` 会列出），例如 `flint option open-webui keep-admin-settings on`。下次启动起生效 |
| `flint auto-start <id> on\|off` | 设置 Flint（应用或 `flint serve`）启动时是否自动启动它 |
| `flint start --all`、`flint stop --all` | 启动「全部启动」中所有已安装的服务（先启动它们使用的服务）并等待每个都运行起来；或停止所有正在运行的服务。每个服务输出一行（`--json`：`{id, outcome, reason}` 列表，outcome 为 `running`/`stopped`/`skipped`/`failed`）；有任一失败时以非零状态退出 |
| `flint auto-restart <id> on\|off` | 服务在运行后意外停止时自动重启（应用市场中的工具默认开启，自己的应用默认关闭）。依次等待 2、4、8、16、32 秒；10 分钟内意外停止 6 次后放弃，并以 `restart_gave_up` 给出最后的错误。未设置时使用默认值（没有 `restartOnFailure`） |
| `flint in-start-all <id> on\|off` | 让服务参与「全部启动」（默认）或不参与；「全部启动」中的服务所使用的服务仍会启动 |
| `flint events` | 实时输出每一次变化 |
| `flint call <方法> [json]` | 发送原始请求（见下文） |
| `flint recipe init <id> --version <v> [--kind python-uv\|node\|binary] [--github owner/repo] [--mcp] [--port N]` | 在 `registry/` 中生成一个新数据配方作为起点（见[贡献指南](CONTRIBUTING.md)） |
| `flint recipe lock <id> [--check]` | 使用 Flint 仓库中的脚本，为配方的每个版本和平台生成（或检查）锁文件或压缩包锁定信息 |
| `flint recipe test <id\|文件夹\|文件.recipe.yaml> [--version V] [--keep]` | CI 对每个配方运行的检查：启动一个带该配方的临时 Flint，登记版本，运行 `scripts/smoke/<id>.setup.sh`，安装、启动直到健康和接口检查通过，运行 `scripts/smoke/<id>.py` 发送一次真实请求，打印 `MEASURED` 磁盘占用，然后停止并删除。失败时打印服务日志并保留数据文件夹 |
| `flint serve` | 不打开应用直接管理服务，直到 Ctrl-C 或 SIGTERM；启动时自动启动设为 `auto-start` 的服务（加 `--no-auto-start` 跳过），退出时停止其服务。`--recipe-dir <文件夹或 .recipe.yaml>` 额外提供本地数据配方（`source: local`），并关闭在线目录检查 |

`start`、`stop`、`install`、`switch` 默认会等待。传 `--no-wait` 在请求被接受后立即返回，或用 `--timeout <秒>` 限制等待时间。

全局选项：`--json`；`--data-dir <目录>`（或 `FLINT_DATA_DIR`）使用其他数据目录。

## 输出与退出码

使用 `--json` 时，每条命令在 stdout 输出恰好一个 JSON 值（`events` 每行一个）。错误也输出到 stdout：`{"error": {"code": "...", "message": "..."}}`，code 是稳定的，message 为英文。

| 退出码 | 含义 |
|---|---|
| 0 | 成功 |
| 1 | Flint 拒绝了请求或服务失败，例如 `port_in_use`、`startup_failed` |
| 2 | 命令行参数无效 |
| 3 | 此数据目录没有正在运行的 Flint |
| 4 | 服务稳定下来之前已超过 `--timeout` |

典型的 Agent 用法：

```sh
id=$(flint --json add ./launcher.yaml | jq -r .id)
flint --json start "$id" --timeout 120 | jq -r .endpoint   # http://127.0.0.1:3000
flint logs "$id"
flint stop "$id"
```

## 本地 socket

`flint` 只是本地 socket 的一个轻量客户端，任何程序都可以直接使用这个 socket。macOS 和 Linux 上它是数据目录中的 `flint.sock`，只有你的用户能打开；Windows 上它是一个命名管道，名称由数据目录路径推导。运行 `flint serve` 可以看到地址。

每行发送一个 JSON 对象，每行读取一个回复：

```json
{"id": 1, "method": "start", "params": {"id": "my-app"}}
{"id": 1, "result": null}
```

方法有 `hello`、`snapshot`、`catalog`、`runtimes`、`doctor`、`get`、`save`、`add_release`、`versions`、`switch`、`runtime_get`、`runtime_update`、`runtime_repair`、`runtime_remove`、`updates`、`update`、`set_update_policy`、`read_manifest`、`install`、`start`、`stop`、`set_auto_start`、`acknowledge`、`removal_preview`、`remove`、`logs`、`log_path` 和 `subscribe`。错误以 `{"id": 1, "error": {"code", "params", "message"}}` 返回。`subscribe` 的回复携带一份快照，此后该连接只传输事件：`{"event": "service_changed", "service": {...}}` 或 `{"event": "service_removed", "id": "..."}`。空行用于保活。

在你的用户账户内，这个 socket 不做额外认证，与数据目录中的文件一样：任何以你的身份运行的程序都能启动你登记过的命令。
