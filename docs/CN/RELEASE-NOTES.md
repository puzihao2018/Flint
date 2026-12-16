# Flint 0.1.19 · Open WebUI、ComfyUI，以及能互相配合的服务

[English](https://github.com/puzihao2018/Flint/blob/v0.1.19/docs/EN/RELEASE-NOTES.md)

0.1.18 已打标签但从未发布（构建失败）；本版本包含它的全部改动。

**新增两个应用。**
- **Open WebUI** 0.14.0：面向语言模型的聊天网页（CPU；macOS 14+、Windows、Linux）。一键连接到 llama.cpp 服务。它为单人使用，不需要登录页面，只在这台电脑上监听。
- **ComfyUI** 0.49.1：基于节点的图像生成编辑器（macOS 14+、Windows、Linux）。在 Apple Silicon 上使用 Apple GPU；在有 NVIDIA 显卡的电脑上，Flint 会选择 NVIDIA 版本（CUDA 13.2，需要 580 或更新的驱动）。**改用 CPU 版本** 一键切回。模型、工作流和输出都保存在服务的数据目录中。

**服务可以使用其他服务。** 能对接语言模型的应用会在页面上提供 **连接到 llama.cpp 服务**（或 `flint connect`）。如果那个服务没有运行，Flint 会提示启动它；如果它的端口变了，应用会使用新的地址。

**全部启动和全部停止**，在服务列表、快捷面板和托盘菜单中（`flint start --all`、`flint stop --all`）。被其他服务使用的服务会先启动。取消勾选 **包含在全部启动中** 即可排除某个服务。

**更友好的开始。** 还没有服务时，Flint 会显示简短的欢迎页，推荐三个适合这台电脑的工具，可一键 **安装**。新的数据目录不再预先添加服务。

**深色主题。** Flint 跟随系统的浅色或深色设置，也可以在 **设置 → 外观** 中选择。

**大小与版本对应。** 应用目录和版本选择会显示 Flint 在这台电脑上将安装的版本所占空间，例如 Linux 上 ComfyUI 的 NVIDIA 版本约 7.2 GB。

**服务保持运行，并说明问题所在。**
- 服务自行停止后会被重新启动（**意外停止时自动重启**，应用目录中的工具默认开启），每次重试间隔逐渐变长，多次失败后放弃并说明原因。健康检查持续失败时，服务会显示检查看到的情况。
- 安装或启动因无法联网、下载中断、磁盘已满或缺少系统库而失败时，服务会用平实的话说明原因和下一步，**重试**会从中断处继续：已完成的下载会保留，应用压缩包也能断点续传。
- 服务页的 **管理已安装的版本** 列出每个已安装版本的大小（含模型）和使用者，每个都可 **删除**。旧版本（包括自成一个服务的旧版本，例如 "MinerU 4.0.12"）会连同只有它使用的模型一起删除，并显示释放了多少空间。
- 确认对话框现在会等待你的回答。之前 **删除**、**退出** 和 **安装更新** 会在问题还显示时就直接执行。
- `flint serve` 已在运行时，应用打开后会连接到它并显示同样的服务，而不是拒绝启动；`flint serve` 退出后，应用会接管。应用运行时启动 `flint serve`，它会等待并在应用退出后接管。
- 设置中的 **安装命令行工具** 在 macOS 和 Windows 上无需管理员权限即可把 `flint` 加入 PATH，`flint doctor` 会显示它是否在 PATH 中。

**Linux：用 apt 安装和更新。**

**在 Debian 和 Ubuntu 上用 apt 安装（推荐）。** Flint 现在有已签名的 apt 软件源。添加一次后，新版本会随常规系统更新一起到来：

```sh
sudo wget -qO /usr/share/keyrings/flint-archive-keyring.gpg https://puzihao2018.github.io/Flint/apt/flint.gpg
printf 'Types: deb\nURIs: https://puzihao2018.github.io/Flint/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/flint-archive-keyring.gpg\n' | sudo tee /etc/apt/sources.list.d/flint.sources >/dev/null
sudo apt update && sudo apt install flint
```

手动安装 .deb 效果相同：安装包会自动添加 Flint 的 apt 软件源，之后的版本通过 `sudo apt upgrade` 和 Ubuntu 的「软件更新器」到来。`sudo apt remove flint` 会同时移除该软件源。

**已经在用 .deb（0.1.15 到 0.1.17）？** Flint 会最后一次在应用内提供这次更新：点击「更新」，输入密码后安装。从 0.1.19 起由 apt 保持 Flint 最新。如果从 0.1.17 或更早版本的应用内更新失败，请手动下载并安装一次 0.1.19 的 .deb，之后由 apt 负责更新。

**.deb 安装不再显示应用内更新按钮。** 这类安装由 apt 更新 Flint，Flint 不再自行下载或安装更新。「设置 → 更新」会说明这一点，有新版本时显示要运行的命令（`sudo apt update && sudo apt install --only-upgrade flint`）。`flint doctor` 会显示 Flint 的安装方式和更新方式。

**其他 Linux 发行版：** 仍可使用 AppImage，它和 macOS、Windows 版本一样在应用内自动更新。

**请注意**
- **GPU 版本仍未在真实硬件上验证**，包括 ComfyUI 的 NVIDIA 和 Apple GPU 版本，以及 llama.cpp 的 Metal、Vulkan 和 CUDA 12 版本。ComfyUI 的 NVIDIA 版本在 CI 中可以安装，但尚未在真实的 NVIDIA 显卡上运行过。
- **ComfyUI 暂不支持自定义节点。**
- **Open WebUI** 没有登录页面，因此使用这台电脑同一账户的任何人都可以打开它。它的许可证在 BSD-3-Clause 之外附加了一条关于保留名称和标志的条件，详见其页面。

**macOS：**打开 DMG，将 Flint 拖入「应用程序」，或在 Flint 中点击「更新到 0.1.19」。需要 macOS 13 及以上的 Apple Silicon 设备（Open WebUI 和 ComfyUI 需要 macOS 14）。本版使用 ad-hoc 签名，尚未经过 Apple 公证。

**Windows：**运行 `Flint-0.1.19-windows-x64-setup.exe`，为当前用户安装，无需管理员权限。安装程序暂未进行代码签名，SmartScreen 可能提示风险，选择「更多信息」后点击「仍要运行」。

**Linux：**在 Debian 和 Ubuntu 上按上文用 apt 安装，或安装 .deb（`sudo apt install ./Flint-0.1.19-linux-amd64.deb`），它会自动添加 apt 软件源。在其他发行版上，为 AppImage 添加执行权限后运行。基于 Ubuntu 22.04 构建。

每个安装包都包含 `flint` 命令行。手动升级前请先停止运行中的服务并退出 Flint。附件校验值见 SHA256SUMS.txt（macOS）、SHA256SUMS-windows-x64.txt 和 SHA256SUMS-linux-amd64.txt。
