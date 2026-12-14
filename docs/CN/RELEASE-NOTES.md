# Flint 0.1.16 · 更多应用、版本切换与运行时

[English](https://github.com/puzihao2018/Flint/blob/v0.1.16/docs/EN/RELEASE-NOTES.md)

**应用目录新增三个应用**，均可一键安装，并在 CI 中于 macOS、Windows 和 Linux 上安装、启动并实际调用：**Docling Serve**（通过本地 HTTP API 把 PDF、Office、HTML 和图片转换为 Markdown 或 JSON）、**llama.cpp server**（运行 GGUF 语言模型，提供兼容 OpenAI 的 API 和内置聊天页面；在服务中选择模型文件或 Hugging Face 仓库）以及 **Playwright MCP**（通过 MCP 为 AI Agent 提供真实浏览器，并附可直接复制的客户端配置）。应用目录改为可搜索、按分类筛选的卡片网格，每张卡片会说明该应用能否在这台电脑上运行、使用哪个版本。

**像 LM Studio 一样切换版本。** 在服务的**版本**中选择其他版本：Flint 会停止服务，按需安装该版本，再启动并检查，端口、设置和地址保持不变。如果新版本未通过检查，Flint 会自动切换回原版本并说明原因。**并行运行其他版本**则会另建一个服务。MinerU 4.0 与 4.1 使用各自的数据文件夹，切换回去时恢复。

**运行时。** 设置与存储 → 运行时列出每个已安装的版本，以及大小、使用它的服务和最近使用时间。正在使用的版本不能删除；**删除未使用的运行时**释放其余空间，**修复**重新安装某个版本。Flint 从不自动删除。

**硬件检查。** 设置与存储 → 硬件（或 `flint doctor`）显示显卡、显存，以及 Metal、CUDA、DirectML、Vulkan 和 ROCm 是否可用。

**随电脑启动。** Flint 可以在登录时于后台打开；在服务上勾选**随 Flint 启动**，Flint 启动时就会启动它。注销或关机时，服务现在会被正常停止。

**端口。** 新服务优先使用应用的常用端口，被占用时使用下一个空闲端口；端口被其他程序占用时，错误提示会提供**改用端口 N 并启动**。

**面向 Agent 和脚本：** 新增 `flint switch`、`flint versions`、`flint runtime get|update|repair|rm`、`flint catalog`、`flint doctor`、`flint model`、`flint port`、`flint mcp-config` 和 `flint auto-start`，均支持 `--json`。内置应用现在可以只用数据描述：配方、目录条目和依赖锁。

**请注意**
- **GPU 版本尚未在真实硬件上验证。** llama.cpp 的 Metal、Vulkan 和 CUDA 12 版本在应用中标注为未验证。CI 在 Linux 上运行 CPU 版本、在 GitHub 的 Mac 运行器上运行 Metal 版本、在 Windows 上运行 Vulkan 版本。
- **已安装的 MinerU 会在首次启动时迁移**到新的运行时目录（`runtimes/`）。不会重新下载，模型也不移动。上次退出时仍在运行的服务会保留原目录，下次启动再迁移。

**macOS：**打开 DMG，将 Flint 拖入「应用程序」，或在 Flint 中点击「更新到 0.1.16」。需要 macOS 13 及以上的 Apple Silicon 设备。本版使用 ad-hoc 签名，尚未经过 Apple 公证。

**Windows：**运行 `Flint-0.1.16-windows-x64-setup.exe`，为当前用户安装，无需管理员权限。安装程序暂未进行代码签名，SmartScreen 可能提示风险，选择「更多信息」后点击「仍要运行」。

**Linux：**安装 .deb（`sudo apt install ./Flint-0.1.16-linux-amd64.deb`），或为 AppImage 添加执行权限后运行。基于 Ubuntu 22.04 构建。

每个安装包都包含 `flint` 命令行和应用内更新。手动升级前请先停止运行中的服务并退出 Flint。附件校验值见 SHA256SUMS.txt（macOS）、SHA256SUMS-windows-x64.txt 和 SHA256SUMS-linux-amd64.txt。
