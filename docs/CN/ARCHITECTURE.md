# 架构与数据

[English](../EN/ARCHITECTURE.md)

Engine 位于 `crates/flint-core`，所有前端共用一个入口：`{"method":"start","params":{"id":"..."}}` 这样的请求交给 `Engine::handle`，以 JSON 返回；之后服务的每次变化（状态、阶段、错误、进程）都以 `service_changed` 或 `service_removed` 事件推送给订阅者。React 主窗口和菜单栏 WebView 正是这样使用的：一个 Tauri command 转发请求，应用把事件作为 `core-event` 转发给界面，不再轮询。`flint` 命令行和本地 socket 上的任何程序使用同样的请求和事件，见[命令行与 Agent 接入](CLI.md)。同一时间只有一个进程（应用或 `flint serve`）托管一个数据目录，由 `flint.lock` 文件锁保证。Engine 管理配置、安装任务、服务进程组、健康检查和日志；关闭窗口不会关闭 Engine，明确退出会停止受管服务。

macOS 数据根目录：`~/Library/Application Support/local.flint.services/`。开发可用 `FLINT_DATA_DIR` 覆盖。

| 路径 | 内容 |
|---|---|
| `services.json` | 服务配置，原子写入 |
| `runtimes/<应用包>/<版本>+<变体>/` | 运行时目录：每个应用包、版本和硬件变体（cpu、metal、cuda12、directml、vulkan、rocm）一个环境（`env/`），附 `requirements.lock` 和 `runtime.json`。服务在 services.json 中用 `runtime` 指向它，多个服务可共用。`flint runtime ls` 可列出 |
| `runtimes/python/` | uv 管理的 Python |
| `models/mineru/`、`models/mineru-4.0.12/` | 模型；保留 4.1 旧路径以兼容既有安装 |
| `instances/<id>/data/` | 应用配置及持久数据 |
| `instances/<id>/service.log` | 安装和服务日志 |
| `cache/` | 可复用下载缓存 |

服务固定监听选定端口，冲突时失败；启动后检查端口是否归属受管进程树（macOS 用 lsof，Linux 读 /proc，Windows 读 TCP 表）。macOS 和 Linux 上每个服务在独立进程组中运行：停止先发 SIGINT，等待后升级到 SIGTERM/SIGKILL。Windows 上每个服务在 Job Object 中运行：停止时一次结束整个 Job，Flint 意外退出时 Job 也会结束。意外退出保留中断记录，不根据旧 PID 自动接管或终止其他进程。macOS 和 Linux 上，主动脱离进程组的后台程序不受完整管理。

命令按用户终端的方式查找：macOS 和 Linux 通过用户的登录 shell（`$SHELL` 为 sh、bash、zsh、dash 或 ksh 时使用它，否则用 zsh 或 sh），Windows 通过 PATH 和 PATHEXT，因此 `npm` 能找到 `npm.cmd`。所有操作系统相关代码集中在 `crates/flint-platform`。

自定义命令在当前用户权限下执行，独立环境不是安全沙箱。命令参数 `${port}` 仅替换为已验证整数；其他 shell 语法保持原意。导入清单先展示配置，不立即执行。

当前没有独立 supervisor、自动重启和持续运行日志轮换。日志在下次启动时超过 8 MiB 才轮换；UI 返回最后 64 KiB。模型源目前没有锁定到不可变 commit。

清单 0.2 导入为自定义实例配置：appId/应用 version 与本机 id 分离，run/installSteps 持久化；旧配置缺省为空，兼容旧 shell command。结构化命令不拼接 shell 源码；args/env 只展开规定的四个变量。安装复用已有进程组、日志、取消流程，失败保持 installed=false，改工作目录或安装步骤使安装状态失效。导入器与离线 flint-manifest 校验器共用解析逻辑。
