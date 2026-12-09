# Flint 0.1.14 · macOS alpha

[English](https://github.com/puzihao2018/Flint/blob/v0.1.14/docs/EN/RELEASE-NOTES.md)

新增从 GitHub Release 一键应用内更新。Flint 在启动时和每天两次检查更新（可关闭），在侧栏、菜单栏面板和设置中显示新版本，校验更新签名后停止服务并重启。标签发布现在会附带签名的更新压缩包和 `latest.json`。

内部结构上，引擎拆分为不依赖桌面框架的 `flint-core` crate，并新增 `flint-platform` 层，在 macOS、Linux 和 Windows 上统一处理进程、端口和 shell 查找。核心已在三个系统上测试；本版仍只发布 macOS 安装包。

打开 DMG，将 Flint 拖入「应用程序」。升级时先停止运行中的服务，再退出旧版 Flint。0.1.13 及更早版本无法自我更新，需要手动安装本版一次；之后的版本可在应用内通过「更新到 …」安装。ZIP 包含相同的应用，附件校验值见 SHA256SUMS.txt。本版适用于 macOS 13 及以上的 Apple Silicon 设备，使用 ad-hoc 签名，尚未经过 Apple 公证。
