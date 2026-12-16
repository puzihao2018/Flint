# macOS 发布指南

[English](../EN/MACOS-RELEASE.md)

首发仅生成 **Apple Silicon / arm64** 安装包。Intel 需要单独的 uv、Python 依赖锁及真实 MinerU 验证；不要把当前二进制标记为 universal。

## 本地构建

在干净克隆中安装 Xcode Command Line Tools、Python 3.9+、Node 24 和 rustup，然后执行：

```sh
npm ci
npm test
npm run release:mac
cd release/0.1.14
shasum -a 256 -c SHA256SUMS.txt
```

产物：DMG（Flint.app + Applications 快捷链接）、ZIP、SHA256SUMS.txt、BUILD-INFO.json、MIT LICENSE 和 Release 说明。DMG 和 ZIP 中是同一个经过签名验证的应用。MinerU 包、模型、用户配置与日志不在发行包里。

资源脚本会校验 uv 固定下载包及二进制的 SHA-256；构建时从锁定依赖收集第三方声明，放入 app 资源。许可证清单覆盖本机目标依赖及构建依赖，是可审查的清单，不是法律兼容性保证。

当前签名为 **ad-hoc**。它用于验证本地包完整性，并非 Apple 对开发者身份或软件的公证。Release 必须保留这一说明。

## GitHub Actions

`.github/workflows/macos.yml` 使用 `macos-15` arm64 runner，并用 `scripts/release-desktop.py` 在 windows-2025 上构建 Windows 安装程序、在 ubuntu-22.04 上构建 Linux AppImage 和 .deb：PR / main 推送执行测试和打包，上传 Actions artifacts；版本标签再创建包含三个平台附件的 **draft + prerelease**，以及覆盖所有已签名平台的 `latest.json`，供人工检查后发布。不会自动把草稿公开。

1. 确认 GitHub 仓库名称、所有者和可见性，推送源码。
2. 确认 main 的 CI 通过。
3. 核对 package.json、package-lock.json、Cargo.toml、Cargo.lock 和 tauri.conf.json 的版本一致；更新 CHANGELOG 和 RELEASE-NOTES。
4. 将版本更新合并到 main。`.github/workflows/tag-release.yml` 随后为新版本打标签（例如 `v0.1.15`）并运行发布构建，因为工作流创建的标签不会触发其他工作流。手动推送标签仍然可用；已有标签的版本会被跳过。
5. 检查 Release 草稿附件，核验安装包和校验值后发布。

工作流拒绝不匹配的标签，以及覆盖已公开的同名 Release。GitHub 自动生成的源码归档不包含 uv 与模型；构建时按固定校验下载 uv。

v0.1.12 已经通过 GitHub 托管构建。runner 类型依据 [GitHub 官方 runner 表](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)。

## 应用内更新

Flint 通过 [Tauri updater](https://v2.tauri.app/plugin/updater/) 从 GitHub Release 自我更新。标签构建会向 Release 草稿额外上传 `Flint-<版本>-macOS-arm64.app.tar.gz`、它的 minisign 签名和 `latest.json`。已安装的 Flint 查找最新的已发布（非草稿）且带 `latest.json` 的 Release，核对清单版本与标签一致，下载压缩包，并且只有在签名与应用内置公钥匹配、且签名绑定的就是该版本时才安装。发布草稿即发布更新。

仓库所有者需要一次性配置：

1. 在本机生成密钥对并设置密码：`npx tauri signer generate -w ~/.tauri/flint-updater.key`。备份私钥和密码；丢失后已安装的版本将无法再更新。
2. 添加两个仓库 Secret：`gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/flint-updater.key` 和 `gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。
3. 把 `~/.tauri/flint-updater.key.pub` 的内容填入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey` 并提交。公钥为空的构建不会检查更新，而是提示无法自动更新。

只有标签构建能读取这两个 Secret，缺少时构建失败。`scripts/updater-manifest.py` 会拒绝其他密钥签名或绑定其他版本的压缩包。本地构建如需签名，在 `npm run release:mac` 前导出这两个环境变量。

### apt 软件源（Linux）

Debian 和 Ubuntu 上的安装由 apt 更新，而不是应用内更新。`.github/workflows/pages.yml` 用最新三个已发布 Release 的 .deb 构建签名的 apt 软件源（`scripts/build-apt-repo.py`），发布在 https://puzihao2018.github.io/Flint/apt，公钥位于 `/apt/flint.gpg`。发布 Release 时会在 main 上重新运行该工作流（`apt-release.yml`）。Release 中的 .deb 会自行安装对应的 apt 软件源和公钥。两者都使用 `APT_GPG_PRIVATE_KEY` Secret：一个无密码、ASCII 格式的 GPG 私钥，与 updater 密钥分开（`gpg --quick-gen-key "Flint apt repository" ed25519 sign never`，然后 `gpg --armor --export-secret-keys <id> | gh secret set APT_GPG_PRIVATE_KEY`）。请备份：换新密钥需要每个 apt 用户重新获取公钥。缺少该 Secret 时不发布软件源，Release 中的 .deb 也不会添加软件源，但发布构建仍会成功。Pull request 会用临时密钥构建 .deb，并在干净的 Ubuntu 容器中测试通过 apt 安装、升级和卸载（`scripts/smoke/apt-channel.sh`）。

Release 的 `latest.json` 仍包含已签名的 .deb（`linux-x86_64-deb`），因此 apt 软件源出现之前的 .deb 安装（0.1.15 至 0.1.17）可以在应用内更新一次；新版本会添加 apt 软件源，之后由 apt 接管。

更新由 updater 自带的 HTTP 客户端下载，macOS 不会给新应用加隔离属性，更新后 Gatekeeper 不会再次弹窗。每个 ad-hoc 构建的代码签名都不同，macOS 可能会重新询问 Flint 已获得的隐私权限。如果当前用户无法写入 `/Applications` 中的应用，替换时会要求输入管理员密码。

## Developer ID 签名与公证

如需让普通用户顺畅安装，准备 Apple Developer ID Application 证书和 Apple 公证凭据；不要将私钥或密码提交到仓库。按 [Tauri macOS 签名文档](https://v2.tauri.app/distribute/sign/macos/) 配置 `APPLE_SIGNING_IDENTITY` 和公证环境变量。Tauri 构建阶段可签名并公证 app。

打包已签名的 app 时使用：

```sh
python3 scripts/release-macos.py --skip-build --signing preserve
```

该模式拒绝 ad-hoc 签名，不会重新签坏已有 Developer ID 签名。它不替你申请证书，也不自动公证 DMG。对最终 DMG 使用 `xcrun notarytool submit --wait`，成功后 `xcrun stapler staple` 并验证，再重新生成校验值。只有实际通过验证后才能把 Release 的“未公证”说明改掉；ZIP 应包含已 stapled 的 app。

当前仓库没有配置 Developer ID 凭据或启用自动公证。

## 安装验证

- 打开 DMG，拖入 Applications，卸载镜像后启动应用。
- 从菜单栏打开/关闭主窗口；后台应不占 Dock。
- 用示例服务检查启动、健康状态、端口修改、停止与退出。
- 用选定 MinerU Release 实测 PDF 解析；模型下载耗时不属于普通 CI 测试。
- 更新前正常退出旧版 Flint，避免打断解析；数据目录保持不变。
