const zh = {
  skip: "跳到正文",
  navCatalog: "应用市场",
  navAgents: "给 Agent 用",
  navFaq: "常见问题",
  navInstall: "下载",
  alpha: "0.1.19 测试版 · macOS、Windows、Linux · 免费开源",
  heroTitle: "本地 AI 工具，<br><em>一键就绪。</em>",
  heroDescription:
    "从应用市场一键安装 MinerU、Docling、llama.cpp、Whisper 语音、私密搜索等工具。安全切换版本，任何 Agent 都能通过固定的本地地址调用。不用终端，不用 Docker。",
  getFlint: "下载 Flint",
  seeHow: "看看效果",
  heroOther:
    '也支持<a href="#download">其他系统</a>。安装包暂未代码签名：<a href="#faq-signing">打开时会看到什么</a>。',
  heroAlt: "在 Flint 应用市场打开 Docling Serve，安装、启动并复制本地地址。",
  heroCaption: "真实录屏：从应用市场安装 Docling Serve，启动后复制地址。",
  catalogTitle: "可以运行什么",
  catalogBody:
    "每个工具都按固定、可复现的依赖锁定安装到独立环境，用真实请求检查，并每周在其支持的每个系统上由 CI 测试。新工具通过签名的在线应用目录发布，无需更新 Flint。",
  catalogFoot:
    '也可以添加你自己的工具：任何带启动命令的 Web 应用、HTTP API 或 MCP 服务，或附带 <a href="#developers">launcher.yaml</a> 的项目。',
  f1Title: "一键安装",
  f1Body:
    "首次打开 Flint 会推荐三个适合这台电脑的工具。应用市场会告诉你每个工具能否在这台电脑上运行、占用多少磁盘、使用什么许可证。点击安装，Flint 搭建环境、下载模型，确认 API 正常响应后才标记为就绪。",
  f1Alt: "Flint 欢迎页为这台电脑推荐三个工具，每个都有安装按钮。",
  f4Title: "装好就能用",
  f4Body:
    "运行中的服务会给出一段可直接复制运行的示例：curl 命令、OpenAI 兼容的 Base URL 或 MCP 客户端配置，还有打开网页或 API 文档的按钮。Agent 通过 flint get --json 拿到同样的示例。",
  f4Alt: "运行中的 Docling Serve 服务：可复制的 curl 示例和打开 API 文档的按钮。",
  f5Title: "应用市场持续更新",
  f5Body:
    "新工具和新版本无需更新 Flint 就会出现，应用目录经过签名并用发布密钥校验。你在用的工具有新版本时，Flint 会提示有可用更新并显示发布说明。更新本质上是一次版本切换，失败会自动回滚。",
  f5Alt: "Flint 设置：在线应用目录，已签名并校验。",
  f6Title: "工具之间可以协作",
  f6Body:
    "Open WebUI 提供聊天网页，llama.cpp server 运行模型。在 Open WebUI 的服务页把两者连接起来，Flint 每次启动时都会传入当前地址。全部启动会启动所有已安装的服务，被其他服务使用的会先启动。",
  f6Alt: "Flint 中的 Open WebUI 服务，已连接到本机运行的 llama.cpp server。",
  f7Title: "浅色或深色",
  f7Body: "Flint 跟随系统外观，也可以在设置中选择浅色或深色。",
  f7Alt: "深色主题下的 Flint，显示运行中的 Docling Serve 服务。",
  f2Title: "切换版本，随时可退",
  f2Body:
    "在服务页选择其他版本。Flint 会停止服务、按需安装、启动并检查；任何一步失败都会自动切回原版本。也可以让两个版本并行运行，并删除不再使用的版本及其模型。",
  f2Alt: "MinerU 服务已切换到 4.0.12，检查通过，并提供切回按钮。",
  f3Title: "常驻后台，不打扰你",
  f3Body:
    "关闭窗口后服务继续运行。菜单栏或托盘显示状态、复制地址。设置登录时启动 Flint，并让服务随 Flint 启动，需要时它们已经就绪。服务意外停止时会自动重启。",
  f3Alt: "Flint 快捷面板，列出正在运行的服务及其地址。",
  agentsTitle: "也为 Agent 而生",
  agentsBody:
    "应用里的每个操作都有对应的 flint 命令：等待健康检查通过，加 --json 输出 JSON，让编程 Agent 拿到稳定的地址，而不是一个要看管的进程。MCP 服务通过 Streamable HTTP 提供，任何 MCP 客户端都能按 URL 连接。",
  cliGuide: "命令行指南",
  aiGuide: "给编程 AI 的指南",
  demoTitle: "在这里试试",
  demoBody: "应用的简化模拟。拨动开关，或打开菜单栏看看。",
  previewHeading: "你的本地工作空间",
  demoLabel: "交互演示",
  services: "我的服务",
  demoLocal: "本地服务",
  running: "运行中",
  stopped: "已停止",
  mineruKind: "文档解析 · HTTP API",
  doclingKind: "文档转换 · HTTP API",
  mcpKind: "浏览器工具 · MCP（Streamable HTTP）",
  endpoint: "服务端点",
  healthy: "✓ API 检查通过",
  mcpHealthy: "✓ MCP 初始化通过",
  stoppedHealth: "启动后即可使用此地址",
  port: "端口",
  environment: "版本",
  stopService: "停止服务",
  startService: "启动服务",
  menuBar: "菜单栏",
  trayNote: "关闭主窗口，服务继续运行。",
  demoCaption: "试试开关。此演示不会启动真实服务。",
  compareTitle: "与其他工具的区别",
  compareBody: "Flint 可以和你已经在用的工具并存。",
  cWant: "如果你想要…",
  cReach: "可以选择",
  cFlint: "Flint 的不同之处",
  c1Want: "海量社区一键 AI 应用",
  c1Flint:
    "更小、经过审核的应用市场：每个条目都有固定的依赖锁定、健康检查，并每周在其支持的每个系统上由 CI 测试。每个工具都是常驻服务，地址固定，可切换版本并自动回滚，还有给 Agent 用的命令行。",
  c2Want: "与大模型聊天或提供模型服务",
  c2Flint:
    "它们是出色的模型运行器。Flint 管理模型之外的本地工具，例如文档解析和 MCP 服务，也能把 llama.cpp server 作为其中一个服务运行。",
  c3Want: "在容器里运行 MCP 服务",
  c3Flint:
    "原生进程：无需 Docker Desktop，Mac 上的工具可以直接使用 Apple Silicon。也管理 Web 应用和 HTTP API，不只是 MCP。",
  downloadTitle: "下载 Flint",
  downloadVersion:
    "0.1.19 测试版 · macOS 13+（Apple Silicon）· Windows 10/11 x64 · Linux x86-64",
  downloadNote:
    "免费开源。每个版本都包含 flint 命令行。Mac、Windows 和 AppImage 版在校验签名后自动更新；在 Debian 和 Ubuntu 上，由 apt 保持 Flint 为最新。",
  downloadMac: "macOS · DMG",
  downloadWindows: "Windows · 安装程序",
  downloadLinux: "Linux · .deb",
  downloadAppImage: "Linux AppImage",
  downloadApt: "通过 apt 安装",
  downloadAptFallback:
    "Linux：如果从 0.1.17 或更早版本的应用内更新失败，请下载并安装一次 0.1.19 的 .deb，之后由 apt 保持 Flint 为最新。",
  releasePage: "发布说明与校验值",
  installationGuide: "使用指南",
  faqTitle: "常见问题",
  q1: "为什么打开 Flint 时系统会警告？",
  a1: "Flint 的安装包暂未代码签名。macOS 版尚未经过 Apple 公证，首次打开会被拦截：请在<strong>系统设置 → 隐私与安全性</strong>中点击<strong>仍要打开</strong>。Windows 上 SmartScreen 可能提示风险，选择<strong>更多信息 → 仍要运行</strong>。每个版本都附带 SHA-256 校验值，应用内更新会校验签名。代码签名和公证已在路线图中。",
  q2: "会占用多少磁盘空间？",
  a2: "Flint 本身很小。每个工具的环境和模型占用的空间见应用市场，从几百 MB 到几 GB 不等。删除服务时可以一并删除其环境和模型，设置页会显示 Flint 使用的数据目录。",
  q3: "会用到我的显卡吗？",
  a3: "Flint 会按你的硬件选择构建（见 flint doctor）。MinerU 已在 Apple Silicon Mac 上测试。llama.cpp server（Metal、CUDA、Vulkan）和 ComfyUI（Metal、CUDA）会在可用时安装 GPU 构建，但这些 GPU 构建目前只在 CI 中测试过，尚未在真实显卡上验证。在 Windows 和 Linux 上，MinerU 和 Docling 目前使用 CPU 运行。",
  q4: "会把数据发送到外部吗？",
  a4: "没有账号，没有遥测。服务监听 127.0.0.1，在你的电脑上运行。Flint 只在安装工具时下载工具和模型、从本网站获取签名的应用目录、以及从 GitHub 检查 Flint 更新时联网。后两项检查都可以在设置中关闭。",
  q5: "可以添加应用市场以外的工具吗？",
  a5: '可以。填写目录和启动命令即可添加任何 Web 应用、HTTP API 或 MCP 服务，也可以导入 <a href="#developers">launcher.yaml</a>。应用市场条目同样是数据文件：用 flint recipe init、lock 和 test 就能从零做出一个可通过 CI 的 PR。欢迎在 <a href="https://github.com/puzihao2018/Flint/issues">GitHub Issues</a> 中推荐。',
  q6: "支持 stdio 方式的 MCP 服务吗？",
  a6: "Flint 管理的是常驻服务，因此通过 Streamable HTTP 运行 MCP 服务，任何 MCP 客户端都能按 URL 连接。不支持 stdio 和旧式 SSE。",
  developerTitle: "接入你的项目",
  developerBody:
    "填写项目目录和启动命令，或用 launcher.yaml 分享安装步骤、端口和健康检查设置。",
  examples: "查看示例项目",
  copy: "复制",
  copied: "已复制",
  copyFailed: "复制失败，请选中文本复制",
  exampleTitle: "Python 示例 · launcher.yaml",
  issues: "问题反馈",
  changelog: "更新记录",
  mit: "MIT 许可证",
/* catalog:start ref=v0.1.19 */
  "cat-mineru": "把 PDF、扫描件和图片解析为 Markdown 和结构化内容。独立环境，本地 HTTP API。",
  "cat-docling": "通过本地 HTTP API 把 PDF、Word、PowerPoint、HTML 和图片转换为 Markdown、JSON 或 HTML。使用 CPU 运行。",
  "cat-llama-cpp": "在本地运行 GGUF 大语言模型，提供 OpenAI 兼容的 HTTP API 和自带的聊天页面。模型可选本地文件或 Hugging Face 仓库。",
  "cat-llama-cpp-note": "GPU 构建（CUDA 12、Metal、Vulkan）尚未在真实硬件上验证。",
  "cat-playwright-mcp": "让 AI Agent 使用真实浏览器：通过 MCP 打开网页、点击、输入、读取页面和截图。以无界面模式运行 Chromium。",
  "cat-chroma": "用 Chroma 向量数据库存储和检索向量，用于检索增强和 AI 记忆，通过本地 HTTP API 访问。数据保存在服务自己的目录中。",
  "cat-comfyui": "在浏览器的可视化编辑器中连接节点，用扩散模型生成图像（以及视频或音频），也可以通过 API 运行保存的工作流。模型需自行提供；暂不支持自定义节点。",
  "cat-comfyui-note": "GPU 构建（CUDA 13、Metal）尚未在真实硬件上验证。",
  "cat-markitdown-mcp": "让 AI Agent 读取文档和网页：把 PDF、Word、PowerPoint、Excel、HTML 等文件或网址转换为 Markdown，以 Streamable HTTP 方式提供 MCP 服务。",
  "cat-open-webui": "语言模型的聊天网页，支持聊天记录、文档和提示词。可连接到这里的 llama.cpp server，或任何兼容 OpenAI 的 API。",
  "cat-searxng": "在浏览器中使用的私密元搜索引擎：同时搜索 Google、Bing、DuckDuckGo、Wikipedia 等，不追踪、不建立用户画像。",
  "cat-searxng-note": "目前仅支持 macOS、Linux。",
  "cat-speaches": "语音转文字（Whisper）和文字转语音（Kokoro、Piper 音色），提供 OpenAI 兼容的本地 HTTP API。使用 CPU 运行。",
/* catalog:end */
};
const nodes = [...document.querySelectorAll("[data-i18n], [data-i18n-html]")];
const en = Object.fromEntries(
  nodes.map((node) => [
    node.dataset.i18n || node.dataset.i18nHtml,
    node.dataset.i18nHtml ? node.innerHTML : node.textContent,
  ]),
);
Object.assign(en, {
  stopped: "Stopped",
  doclingKind: "Document conversion · HTTP API",
  mcpKind: "Browser tools · MCP (Streamable HTTP)",
  mcpHealthy: "✓ MCP initialization passed",
  stoppedHealth: "Start the service to use this address",
  startService: "Start service",
  copied: "Copied",
  copyFailed: "Copy failed. Select the text to copy it.",
});
let locale = "en";
try {
  if (localStorage.getItem("flint-site-language") === "zh-CN") locale = "zh-CN";
} catch {}
const requestedLanguage = new URLSearchParams(location.search).get("lang");
if (requestedLanguage === "en" || requestedLanguage === "zh-CN") locale = requestedLanguage;
let selected = "mineru";
const serviceData = {
  mineru: {
    name: "MinerU",
    short: "MinerU",
    icon: "M",
    port: 8000,
    environment: "4.1.2 · Python 3.12",
    running: true,
  },
  docling: {
    name: "Docling Serve",
    short: "Docling",
    icon: "D",
    port: 5001,
    environment: "1.42.0 · Python 3.12",
    running: false,
  },
  mcp: {
    name: "Playwright MCP",
    short: "Playwright MCP",
    icon: "P",
    port: 8931,
    environment: "0.0.87 · Node.js",
    running: false,
  },
};
const $ = (id) => document.getElementById(id);
const t = (key) => (locale === "zh-CN" ? zh[key] : en[key]) || en[key] || key;
function renderService(announce = false) {
  const service = serviceData[selected];
  document.querySelectorAll("[data-service]").forEach((button) => {
    const active = button.dataset.service === selected;
    button.setAttribute("aria-selected", String(active));
    button.tabIndex = active ? 0 : -1;
    button.querySelector(".mini-dot").style.background = serviceData[
      button.dataset.service
    ].running
      ? "#5c8d6d"
      : "#abb3a2";
  });
  $("demo-detail").setAttribute("aria-labelledby", "tab-" + selected);
  $("demo-icon").textContent = service.icon;
  $("demo-title").textContent = service.name;
  $("demo-kind").textContent = t(selected + "Kind");
  $("demo-url").textContent =
    "127.0.0.1:" + service.port + (selected === "mcp" ? "/mcp" : "");
  $("demo-port").textContent = service.port;
  $("demo-environment").textContent = service.environment;
  const state = t(service.running ? "running" : "stopped");
  $("demo-state").classList.toggle("stopped", !service.running);
  $("demo-state").querySelector("span").textContent = state;
  $("demo-health").textContent = t(
    service.running
      ? selected === "mcp"
        ? "mcpHealthy"
        : "healthy"
      : "stoppedHealth",
  );
  $("demo-action").textContent = t(
    service.running ? "stopService" : "startService",
  );
  $("service-toggle").setAttribute("aria-checked", String(service.running));
  $("tray-service").textContent = service.short;
  $("tray-state").textContent = state;
  $("tray-url").textContent = $("demo-url").textContent;
  if (announce)
    $("demo-announcement").textContent = service.name + " — " + state;
}
function setLanguage(language) {
  locale = language;
  document.documentElement.lang = locale;
  document.title =
    locale === "zh-CN"
      ? "Flint — 把本地 AI 工具变成一键启动的服务"
      : "Flint — Local AI tools as one-click services";
  nodes.forEach((node) => {
    const key = node.dataset.i18n || node.dataset.i18nHtml;
    if (node.dataset.i18nHtml) node.innerHTML = t(key);
    else node.textContent = t(key);
  });
  $("language").textContent = locale === "en" ? "中文" : "EN";
  $("language").setAttribute(
    "aria-label",
    locale === "en" ? "Switch to Simplified Chinese" : "Switch to English",
  );
  $("tray-toggle").setAttribute(
    "aria-label",
    locale === "en" ? "Show menu bar demo" : "查看菜单栏演示",
  );
  document
    .querySelector(".service-tabs")
    .setAttribute("aria-label", locale === "en" ? "Demo services" : "演示服务");
  document
    .querySelector(".demo-window")
    .setAttribute(
      "aria-label",
      locale === "en" ? "Interactive Flint product demo" : "Flint 交互演示",
    );
  const folder = locale === "en" ? "EN" : "CN";
  document.querySelectorAll("a[data-doc]").forEach((link) => {
    link.href = `https://github.com/puzihao2018/Flint/blob/main/docs/${folder}/${link.dataset.doc}`;
  });
  document.querySelectorAll("[data-i18n-alt]").forEach((img) => {
    img.dataset.enAlt ??= img.alt;
    img.alt = locale === "zh-CN" ? zh[img.dataset.i18nAlt] : img.dataset.enAlt;
  });
  document.querySelectorAll("img[data-zh-src]").forEach((img) => {
    img.dataset.enSrc ??= img.getAttribute("src");
    img.src = locale === "zh-CN" ? img.dataset.zhSrc : img.dataset.enSrc;
  });
  renderPlatform();
  renderService();
  try {
    localStorage.setItem("flint-site-language", locale);
  } catch {}
}
$("language").addEventListener("click", () => {
  setLanguage(locale === "en" ? "zh-CN" : "en");
  const url = new URL(location.href);
  url.searchParams.set("lang", locale);
  history.replaceState(null, "", url);
});
document.querySelectorAll("[data-service]").forEach((button) => {
  button.addEventListener("click", () => {
    selected = button.dataset.service;
    renderService(true);
  });
  button.addEventListener("keydown", (event) => {
    const tabs = [...document.querySelectorAll("[data-service]")];
    const index = tabs.indexOf(button);
    let next;
    if (event.key === "ArrowDown") next = (index + 1) % tabs.length;
    if (event.key === "ArrowUp") next = (index + tabs.length - 1) % tabs.length;
    if (event.key === "Home") next = 0;
    if (event.key === "End") next = tabs.length - 1;
    if (next !== undefined) {
      event.preventDefault();
      tabs[next].click();
      tabs[next].focus();
    }
  });
});
$("service-toggle").addEventListener("click", () => {
  serviceData[selected].running = !serviceData[selected].running;
  renderService(true);
});
function setTray(open) {
  $("tray-preview").hidden = !open;
  $("tray-toggle").setAttribute("aria-expanded", String(open));
}
$("tray-toggle").addEventListener("click", () =>
  setTray($("tray-preview").hidden),
);
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") setTray(false);
});
document.addEventListener("click", (event) => {
  if (!event.target.closest("#tray-preview, #tray-toggle")) setTray(false);
});
$("copy-manifest").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText($("manifest-code").textContent);
    $("copy-manifest").textContent = t("copied");
    $("copy-status").textContent = t("copied");
  } catch {
    $("copy-status").textContent = t("copyFailed");
    $("copy-manifest").textContent = t("copyFailed");
  }
});
// Point the hero button at the download for the visitor's system.
const platform = (navigator.userAgentData?.platform || navigator.platform || "").toLowerCase();
const agent = navigator.userAgent.toLowerCase();
const visitor = platform.includes("win")
  ? "windows"
  : platform.includes("mac")
    ? "mac"
    : platform.includes("linux") && !agent.includes("android")
      ? "linux"
      : null;
const platformNames = {
  mac: ["Download for macOS", "下载 macOS 版"],
  windows: ["Download for Windows", "下载 Windows 版"],
  linux: ["Download for Linux", "下载 Linux 版"],
};
function renderPlatform() {
  if (!visitor) return;
  $("hero-download-label").textContent = platformNames[visitor][locale === "zh-CN" ? 1 : 0];
}
if (visitor) {
  const link = document.querySelector(`.downloads [data-platform="${visitor}"]`);
  $("hero-download").href = link.href;
  document.querySelectorAll(".downloads [data-platform]").forEach((other) => {
    const mine = other === link;
    other.classList.toggle("primary", mine);
    other.classList.toggle("light", !mine);
  });
}
setLanguage(locale);
