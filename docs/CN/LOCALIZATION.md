# 本地化维护

[English](../EN/LOCALIZATION.md)

Flint 0.1.10 提供 `system` / `zh-CN` / `en`。设置在「设置与存储 → 语言」，默认跟随系统。中文系统语言（含 zh-Hant）显示简体中文，其他未支持的语言回退到 English。

## 结构

- `src/locales/zh-CN.json`、`en.json`：同一组消息键。采用中文源文案作为稳定键（类似 gettext），翻译值可独立调整。React 和 Rust 原生菜单共用文件。
- `src/i18n.ts`：纯函数，语言解析、消息查找及插值；无运行时翻译服务或网络请求。
- `src-tauri/src/preferences.rs`：在 Flint 数据目录下保存 `preferences.json`，先写临时文件再替换；写入失败不更新内存。偏好独立于服务配置。
- 主窗口和菜单栏通过 `preferences-changed` 事件同步。应用启动时由 WebView 提供系统语言，显式选择中文/英文时不受系统语言改变影响。
- `crates/flint-core/messages.json`：引擎与桌面外壳的消息目录（错误、进度阶段、日志行）。每条消息有稳定代码（如 `port_in_use_by`）以及带命名占位符的中文和英文文本。引擎返回 `{"code", "params", "message"}`，`message` 为英文，参数本身也可以是消息。界面按所选语言渲染代码（`src/i18n.ts` 的 `describe()`），脚本和代理可以直接按代码判断。未知代码回退到 `message`。Flint 写入服务日志的内容和命令行输出的消息始终为英文：英文是 Flint 的工作语言，应用界面则跟随所选语言。

## 修改文案

UI 中使用 `t("消息键")` 或 `t("删除 {name}", {name})`。完整句子整体翻译，不拼接多个语言片段。添加两份资源时保证键和 `{placeholder}` 集合一致。

`${port}` 等命令示例是文字，不是执行表达式；只传入明确的插值参数。服务名称、路径、版本、命令和日志由用户/服务提供，不进行翻译。无日志时的占位提示是 Flint UI 文案，可翻译。系统文件选择器和系统菜单的语言由操作系统管理。

新增引擎消息：在 messages.json 添加代码及中英文文本，在 Rust 中返回 `msg!("code", name = value)`，不要在 Rust 中拼接句子。端口、PID、路径等诊断值作为参数保留。若代码被使用却不在目录中、目录中有未使用的代码，或占位符不一致，Rust 测试会失败。

## 新增语言

1. 添加与现有键一致的语言 JSON。
2. 扩展 `Locale` / `LanguagePreference`、资源表、系统语言匹配和设置选项。
3. 扩展 Rust `Language`、`resolve_locale` 和原生菜单资源选择。引擎本身无需重复翻译业务逻辑。
4. 增加对应回退/保存/原生菜单测试，在实际窗口检查长文案和可访问名称。

`npm run test:i18n` 检查消息键与占位符一致、UI 静态键覆盖、市场文案、回退、特殊字符插值和嵌套诊断。`npm test` 同时执行 Rust 的语言偏好持久化/写入失败及服务回归测试。自动测试不替代 macOS 原生界面检查。
