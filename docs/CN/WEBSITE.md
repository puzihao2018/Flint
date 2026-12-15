# 项目网站维护

[English](../EN/WEBSITE.md)

网站源码位于 website/，通过 GitHub Pages 部署到[项目官网](https://zihaopu.cn/Flint/?lang=zh-CN)。页面使用静态 HTML、CSS 和 JavaScript，无需后端、远程字体或运行时依赖。

## 本地预览

```sh
npm run site:build
python3 -m http.server 4173 --bind 127.0.0.1 --directory dist-site
```

打开 http://127.0.0.1:4173。构建脚本检查本地资源、页内锚点、重复 ID 和中文翻译覆盖，仅将网站文件复制到 Git 忽略的 dist-site/。页面示例会导出为 launcher-example.yaml，可从仓库根目录运行 `npm run manifest:check -- "$PWD/dist-site/launcher-example.yaml"` 校验。

## 应用市场、截图与分享卡片

网站上的应用卡片和两份 README 中的「可以运行什么」表格都由 `registry/*.json` 生成。页面描述的是已发布的版本，因此应按其标签生成：`python3 scripts/render-catalog.py --ref v0.1.16`。标签会记录在生成的内容中，CI 的 `--check` 按该标签重新生成并比对；不加 `--ref` 时使用当前的 `registry/`。中文描述写在该脚本中，缺少时会拒绝运行。

截图来自干净数据目录上的真实构建：`scripts/screenshots/capture.py` 通过 tauri-driver 驱动应用，真实安装 Docling Serve、Playwright MCP 和两个 MinerU 版本，输出中英文截图、`hero.gif`（小于 5 MB）和 `agent-session.txt`（Agent 部分展示的命令记录）。截图保存在 `docs/images/`，由两份 README 共用，网站构建时复制到 `screens/`。每次发布前，在 **Actions → Screenshots → Run workflow** 运行，把 `screenshots` 产物下载到 `docs/images/`（也可以运行 `python3 scripts/screenshots/fetch.py <run-id>`，从任务日志中读取同样的文件），把 `agent-session.txt` 更新到 README 和网站的 Agent 部分，再用 `NODE_PATH="$(npm root -g)" node scripts/screenshots/social-card.cjs` 重新生成分享卡片 `website/assets/social.png`。应用没有深色主题，因此应用截图均为浅色；网站本身跟随访问者的浅色或深色设置。

## 编辑与部署

- index.html 包含英文文案、页面结构、链接和交互演示的无障碍标记。site.js 管理中文文案、语言偏好、切换服务、菜单栏预览和复制按钮。style.css 定义响应式布局、焦点和减少动画模式。assets/ 使用 Flint 自有图形。
- 演示只模拟操作，不连接用户本机服务。下载按钮直达对应 GitHub Release 中的 macOS DMG、Windows 安装程序以及 Linux .deb 和 AppImage，首屏按钮会指向访问者所用系统的下载。版本变更时同时更新官网（`index.html`，包括 JSON-LD，以及 `site.js` 中的中文版本行）、两份 README 和两份使用指南，并在 Release 发布后再更新，避免链接指向草稿。
- 在仓库 Settings → Pages 将 Source 设为 GitHub Actions。pages.yml 在 PR 检查网站，推送到 main 后部署 dist-site/。设置仓库首页为 Pages 地址。网站修改无需提升桌面应用版本。
- 发布前检查中英文及各自的文档目标、手机窄屏、键盘操作、服务切换、菜单预览、复制和静态资源加载。

页面参考了 [Quay](https://abhi.am/quay) 的本地服务演示和 [Pinokio](https://desktop.pinokio.co/) 的下载与开发者入口。布局、文案、代码和品牌图形由 Flint 项目提供。
