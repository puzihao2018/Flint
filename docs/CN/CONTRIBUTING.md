# 贡献指南

[English](../EN/CONTRIBUTING.md)

请先阅读 README 的开发说明和 [使用指南](USER-GUIDE.md)。PR 描述具体问题、最终行为和实际验证；涉及服务生命周期时运行 `npm test`，涉及界面时运行 `npm run build` 并做相关 UI 检查。CI 还会驱动构建好的应用走一遍主要界面（`scripts/ui-smoke/smoke.py`，`ui-smoke` 任务），在 CSS 规则被丢弃、控件缺失或被遮挡、页面横向滚动、文字看不清时失败，浅色和深色主题都检查；截图在该任务的 `ui-smoke` 制品中。构建和打包使用锁定依赖，不随手升级无关包。

增加服务配方时给出官方来源、准确版本、安装和启动命令、端口参数、退出方式、健康检查及验证平台。AI 生成的配方需要真实运行验证，不能直接标记为支持。见 [版本配方](RELEASES.md)和[接入规范](COMMAND-CONTRACT.md)。运行在受管 Python 环境中的内置应用无需编写 Rust，见[编写内置配方](RECIPES.md)。否则，代码上内置配方是 `crates/flint-core/src/engine/recipes/` 下实现 `Recipe` trait 的一个文件（目录、安装、启动命令、额外健康检查、所属文件），并在 `recipes::all` 中登记，同时添加 registry/<应用包>.json 目录文件。引擎本身不出现具体工具名。

## 向应用目录添加应用

大多数应用不需要写 Rust：一个数据配方就是 `registry/` 中的几个文件，合并后通过在线目录到达所有 Flint，无需发布新版 Flint。在 Flint 仓库中使用 `flint` 命令：

1. `flint recipe init <id> --version <版本>` 生成 `registry/<id>.recipe.yaml` 和 `registry/<id>.json`。npm 包加 `--kind node`，预编译压缩包加 `--kind binary --github owner/repo`，MCP 服务器加 `--mcp`，常用端口用 `--port`。
2. 填写 TODO：一句英文描述、上游地址、许可证、分类、`support` 中的平台、运行命令，以及应用就绪后才返回成功的 `healthPath`。如果健康检查的响应能证明运行的是正确版本，再加上 `check`。见[编写内置配方](RECIPES.md)。
3. `flint recipe lock <id>` 为每个版本和平台生成锁文件（或压缩包锁定信息）。某个平台在本机无法解析时也可以直接推送：CI 的 `locks` 作业会打印缺少的锁文件；保存该作业日志后运行 `python3 scripts/locks-from-ci.py <日志>` 即可写入。
4. `flint recipe test <id>` 在一个临时 Flint 中安装、启动并等待健康检查通过；如果存在 `scripts/smoke/<id>.py`，再发送一次真实请求；最后打印磁盘占用（`MEASURED`）并删除。CI 会在 macOS、Linux 和 Windows 上对拉取请求涉及的每个配方运行同一命令。
5. 使用配方模板创建拉取请求（在 compare 链接后加 `?template=recipe.md`）。

每周一，Catalog upkeep 工作流（`scripts/check-upstream.py`）检查每个应用的上游（PyPI、npm 或 GitHub），并维护一个列出有新版本应用的 `catalog-upkeep` 问题；它不会修改 registry，每个新版本仍需通过包含锁文件和配方测试的 PR 加入。新配方为 `community`（社区）。当 CI 每周在它列出的每个平台上测试它后，维护者会将其标为 `verified`（已验证）。

不要提交运行环境、模型、用户服务配置、API Key、个人文献或完整个人日志。原始问题日志应脱敏；安装包由 Release 流程生成。新的平台支持需要实际安装、启动、解析、停止与托盘验证。

提交的贡献按项目 MIT 许可证提供；新增第三方代码与资源需要保留相应授权和声明。

文档分别维护在 docs/EN 和 docs/CN，同一主题使用相同文件名。项目网站位于 `website/`，运行 `npm run site:build` 后进行桌面、移动端和双语检查；详见 [网站维护](WEBSITE.md)。
