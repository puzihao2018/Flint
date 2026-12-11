# Flint

在自己的电脑上运行 Web 应用、HTTP API 和 MCP 服务，支持 macOS、Windows 和 Linux。项目只需添加一次，之后就能从菜单栏或托盘启停服务、查看运行状态、复制本地地址。脚本和编程 Agent 也可以通过 `flint` 命令行完成同样的操作。

[下载](#获取-flint) · [试用交互演示](https://zihaopu.cn/Flint/?lang=zh-CN) · [English](../../README.md)

![导入项目清单，打开服务开关，复制本地地址。菜单栏示例中，Web 应用正在 3000 端口运行，MCP 服务已停止。](images/menu-bar.png)

**已有 Web 应用？** 导入它的 `launcher.yaml`，或选中项目目录并填写一次启动命令。Flint 会记住端口，关闭主窗口后应用仍在后台运行。

**想安装本地工具？** 在应用市场选择支持的版本，由 Flint 安装独立环境。打开控制台就能检查服务是否就绪、查看运行日志。

## 获取 Flint

**Flint 0.1.15 · alpha。** 校验文件见[发布页](https://github.com/puzihao2018/Flint/releases/tag/v0.1.15)。

| 系统 | 下载 |
| --- | --- |
| macOS 13+，Apple Silicon | [DMG](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-macOS-arm64.dmg)：打开后将 Flint 拖入「应用程序」 |
| Windows 10/11，x64 | [安装程序（.exe）](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-windows-x64-setup.exe)：为当前用户安装，无需管理员权限 |
| Linux x86-64 | Debian/Ubuntu 用 [.deb](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-linux-amd64.deb)，或使用 [AppImage](https://github.com/puzihao2018/Flint/releases/download/v0.1.15/Flint-0.1.15-linux-amd64.AppImage)（`chmod +x` 后运行） |

每个版本都包含 [`flint` 命令行](CLI.md)，并可从 GitHub Release 一键更新。安装包暂未进行代码签名：Mac 版采用 ad-hoc 签名，**尚未经过 Apple 公证**；Windows 上 SmartScreen 可能提示风险，选择「更多信息 → 仍要运行」。暂不支持 Intel Mac。首次部署 MinerU 需要下载依赖和模型。安装、兼容性与卸载说明见[使用指南](USER-GUIDE.md)。

## 接入你的项目

要让用户直接导入你的项目，请随项目提供 [launcher.yaml](../../examples/python-webapp/launcher.yaml)，写明启动命令、端口设置和必要的安装步骤。

[接入规范](COMMAND-CONTRACT.md) · [给编程 AI 的指南](AI-INTEGRATION.md) · [命令行](CLI.md) · [Node 示例](NODE-EXAMPLE.md) · [Python/uv 示例](PYTHON-EXAMPLE.md)

**用脚本或 Agent 控制 Flint？** `flint status --json`、`flint start <id>`（等待健康检查通过）、`flint logs <id> -f` 以及 `flint serve`（不打开应用运行 Flint）的用法见[命令行指南](CLI.md)。

MinerU 提供 HTTP API，不是 MCP。自定义 MCP 服务目前支持 Streamable HTTP，不支持 stdio 和旧式 SSE。

## 开发与贡献

需要 Python 3.9+、Node.js 20.19+（推荐 Node 24）和 rustup；macOS 另需 Xcode Command Line Tools，Windows 和 Linux 另需 [Tauri 依赖](https://v2.tauri.app/start/prerequisites/)。Rust 版本由 `rust-toolchain.toml` 固定。

```sh
npm ci
FLINT_DATA_DIR=/tmp/flint-dev npm run desktop
npm test
npm run release:mac      # Windows 和 Linux 上用 release:desktop
```

[贡献指南](CONTRIBUTING.md) · [架构](ARCHITECTURE.md) · [验证范围](VALIDATION.md) · [更新记录](CHANGELOG.md) · [网站维护](WEBSITE.md)

源码采用 [MIT](../../LICENSE) 许可证。第三方软件与模型保留各自许可证，详见[第三方声明](THIRD-PARTY-NOTICES.md)。
