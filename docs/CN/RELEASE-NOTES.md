# Flint 0.1.17 · 四个新应用、在线目录与更简单的上手

[English](https://github.com/puzihao2018/Flint/blob/v0.1.17/docs/EN/RELEASE-NOTES.md)

**应用目录新增四个应用**，均在 CI 中于其列出的每个系统上安装、启动并实际调用：
- **MarkItDown MCP**：微软的 MCP 服务，把 PDF、Word、Excel、PowerPoint、HTML 和网页转换为 Markdown，供 AI Agent 使用（macOS、Windows、Linux）。
- **Chroma**：开源向量数据库，用于向量嵌入、检索和 AI 记忆，通过本地 HTTP API 访问（macOS、Windows、Linux）。
- **Speaches**：用 Whisper 模型把语音转成文字，用 Kokoro 和 Piper 音色把文字转成语音，提供兼容 OpenAI 的 API（CPU；macOS、Windows、Linux）。
- **SearXNG**：私密的元搜索引擎，同时查询 Google、Bing、DuckDuckGo、维基百科等来源且不追踪你；也可以返回 JSON，方便 Agent 使用搜索结果（macOS、Linux）。

**上手更简单。**
- 在应用目录中点击 **安装** 会添加应用并立即开始安装，服务页显示进度和剩余步骤。
- 运行中的服务会显示 **如何使用**，提供可复制的示例，如 `curl` 命令、兼容 OpenAI 的 Base URL 或 MCP 客户端配置；还有打开其网页或 API 文档的按钮。
- 新服务的名称不再包含版本（如 "Docling Serve"，版本显示在旁边）。已有服务保留原名称。
- 用词更直白（"可在这台电脑上运行 · CPU"，大小以 GB 显示），启动/停止合并为一个按钮，应用卡片显示占用空间。

**应用的更新提醒。** 有新版本时，服务、侧边栏和托盘菜单会显示 **有可用更新**。更新对话框显示发布说明，并在 API 变化时提示。更新就是一次版本切换，失败时 Flint 会自动回退。在每个服务的 **新版本** 中可选择 **提醒我**（默认）、**自动安装补丁更新** 或 **不提醒**。

**应用目录在线更新。** 新应用和新版本现在无需更新 Flint 即可出现。Flint 在启动时和每天一次下载已签名的目录，并用签署 Flint 自身更新的同一把密钥校验。离线或校验失败时，继续使用现有目录。每个应用会说明它在你的平台上的检查方式："每周在 CI 中测试"或"<日期> 人工验证"；人工验证超过六个月后不再计入 **已验证**。可在 **设置与存储 → 应用目录** 中关闭每日检查。

面向 Agent 和脚本：
- 新命令：`flint update`、`flint update-policy`、`flint catalog --refresh` 和 `flint catalog-online`。
- `flint get --json` 现在包含每个服务的使用方式（`usage`）。
- 贡献者无需 Rust 或 Flint 新版本即可添加应用：`flint recipe init`、`flint recipe lock` 和 `flint recipe test`。配方还可以打包只能从自身源码树运行的应用，按 SHA-256 登记，不使用 git clone，也不运行安装脚本。

**请注意**
- **GPU 版本仍未在真实硬件上验证**，包括 llama.cpp 的 Metal、Vulkan 和 CUDA 12 版本。Speaches 在 CPU 上运行。
- **SearXNG 仅支持 macOS 和 Linux**，因为上游项目不支持 Windows。
- **Speaches 的环境较大**，不含模型时约 1.4 GB。

**macOS：**打开 DMG，将 Flint 拖入「应用程序」，或在 Flint 中点击「更新到 0.1.17」。需要 macOS 13 及以上的 Apple Silicon 设备。本版使用 ad-hoc 签名，尚未经过 Apple 公证。

**Windows：**运行 `Flint-0.1.17-windows-x64-setup.exe`，为当前用户安装，无需管理员权限。安装程序暂未进行代码签名，SmartScreen 可能提示风险，选择「更多信息」后点击「仍要运行」。

**Linux：**安装 .deb（`sudo apt install ./Flint-0.1.17-linux-amd64.deb`），或为 AppImage 添加执行权限后运行。基于 Ubuntu 22.04 构建。

每个安装包都包含 `flint` 命令行和应用内更新。手动升级前请先停止运行中的服务并退出 Flint。附件校验值见 SHA256SUMS.txt（macOS）、SHA256SUMS-windows-x64.txt 和 SHA256SUMS-linux-amd64.txt。
