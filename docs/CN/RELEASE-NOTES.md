# Flint 0.1.15 · macOS、Windows 和 Linux alpha

[English](https://github.com/puzihao2018/Flint/blob/v0.1.15/docs/EN/RELEASE-NOTES.md)

Flint 现在除 macOS 外也支持 Windows 和 Linux。本版在 Mac 应用之外新增 Windows x64 安装程序以及 Linux AppImage 和 .deb 安装包。MinerU 4.0.12 和 4.1.2 可以使用各自的依赖锁在 Windows x64 和 Linux x64 上安装，CI 每周在两个系统上安装并解析测试 PDF。

新增 `flint` 命令行和本地 socket：脚本和编程 Agent 可以登记、启动、停止、查看和跟踪服务，输出 JSON 并使用稳定的退出码。`flint serve` 可在不打开应用的情况下运行 Flint。应用和命令行在每个数据目录共用一个 Engine，应用界面改为在状态变化时更新，不再轮询。服务日志中 Flint 自己写入的内容，以及命令行和 Agent 收到的消息，现在统一使用英文；界面仍跟随你选择的语言。

**macOS：**打开 DMG，将 Flint 拖入「应用程序」，或在 Flint 0.1.14 中点击「更新到 0.1.15」。需要 macOS 13 及以上的 Apple Silicon 设备。本版使用 ad-hoc 签名，尚未经过 Apple 公证。

**Windows：**运行 `Flint-0.1.15-windows-x64-setup.exe`，为当前用户安装，无需管理员权限。安装程序暂未进行代码签名，SmartScreen 可能提示风险，选择「更多信息」后点击「仍要运行」。

**Linux：**安装 .deb（`sudo apt install ./Flint-0.1.15-linux-amd64.deb`），或为 AppImage 添加执行权限后运行。基于 Ubuntu 22.04 构建。

每个安装包都包含 `flint` 命令行和应用内更新。手动升级前请先停止运行中的服务并退出 Flint。附件校验值见 SHA256SUMS.txt（macOS）以及 SHA256SUMS-windows-x64.txt 或 SHA256SUMS-linux-amd64.txt。
