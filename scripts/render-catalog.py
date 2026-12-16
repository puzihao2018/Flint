#!/usr/bin/env python3
"""Render the "What you can run" catalog from registry/*.json.

Writes the tables between `<!-- catalog:start -->` and `<!-- catalog:end -->`
in README.md and docs/CN/README.md, and the catalog cards (plus their Chinese
strings) in website/index.html and website/site.js.

  python3 scripts/render-catalog.py               # rewrite the files from registry/
  python3 scripts/render-catalog.py --check       # fail if they are out of date (CI)
  python3 scripts/render-catalog.py --ref v0.1.16 # use the registry as it was at a tag,
                                                  # so the pages match a published release
"""
import html
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# The start marker records the git ref the catalog was rendered from, if any,
# e.g. <!-- catalog:start ref=v0.1.16 -->, so --check re-renders from the same
# release instead of from whatever registry/ holds on main.
START, END = "<!-- catalog:start", "<!-- catalog:end -->"
JS_START, JS_END = "/* catalog:start", "/* catalog:end */"

# Registry text is English. Chinese copy for the README and website lives here,
# or in the entry's own `translations["zh-CN"]`; --check fails when neither has it.
ZH = {
    "mineru": "把 PDF、扫描件和图片解析为 Markdown 和结构化内容。独立环境，本地 HTTP API。",
    "docling": "通过本地 HTTP API 把 PDF、Word、PowerPoint、HTML 和图片转换为 Markdown、JSON 或 HTML。使用 CPU 运行。",
    "llama-cpp": "在本地运行 GGUF 大语言模型，提供 OpenAI 兼容的 HTTP API 和自带的聊天页面。模型可选本地文件或 Hugging Face 仓库。",
    "playwright-mcp": "让 AI Agent 使用真实浏览器：通过 MCP 打开网页、点击、输入、读取页面和截图。以无界面模式运行 Chromium。",
    "markitdown-mcp": "让 AI Agent 读取文档和网页：把 PDF、Word、PowerPoint、Excel、HTML 等文件或网址转换为 Markdown，以 Streamable HTTP 方式提供 MCP 服务。",
    "chroma": "用 Chroma 向量数据库存储和检索向量，用于检索增强和 AI 记忆，通过本地 HTTP API 访问。数据保存在服务自己的目录中。",
    "speaches": "语音转文字（Whisper）和文字转语音（Kokoro、Piper 音色），提供 OpenAI 兼容的本地 HTTP API。使用 CPU 运行。",
    "searxng": "在浏览器中使用的私密元搜索引擎：同时搜索 Google、Bing、DuckDuckGo、Wikipedia 等，不追踪、不建立用户画像。",
}
PROTOCOL = {"http-api": ("HTTP API", "HTTP API"), "mcp-http": ("MCP (Streamable HTTP)", "MCP（Streamable HTTP）")}
EXPOSES = {"web-ui": ("web UI", "网页界面")}
PLATFORMS = [("macos-arm64", "macOS"), ("windows-x64", "Windows"), ("linux-x64", "Linux")]
GPU = {"metal": "Metal", "cuda12": "CUDA 12", "cuda13": "CUDA 13", "cuda13": "CUDA 13", "vulkan": "Vulkan", "rocm": "ROCm", "directml": "DirectML"}


REF = None  # a git ref to read registry/ from, instead of the working tree


def registry_files():
    if REF is None:
        return [p.read_text() for p in sorted((ROOT / "registry").glob("*.json"))]
    names = subprocess.check_output(["git", "-C", str(ROOT), "ls-tree", "--name-only", REF, "registry/"], text=True).split()
    return [subprocess.check_output(["git", "-C", str(ROOT), "show", f"{REF}:{n}"], text=True)
            for n in sorted(names) if n.endswith(".json")]


def packages():
    out = []
    for text in registry_files():
        data = json.loads(text)
        if "releases" in data and "name" in data:
            out.append(data)
    # The most familiar tools first; the rest alphabetically.
    order = ["mineru", "docling", "llama-cpp", "playwright-mcp"]
    out.sort(key=lambda p: (order.index(p["id"]) if p["id"] in order else len(order), p["name"]))
    return out


def size(p):
    """Largest measured disk use of the newest release, in GB, or None."""
    sizes = p["releases"][-1].get("sizes", {})
    totals = [v.get("environment", 0) + v.get("downloads", 0) for v in sizes.values()]
    return round(max(totals) / 1e9, 1) if totals else None


def interface(p, zh):
    i = 1 if zh else 0
    parts = [PROTOCOL.get(p["protocol"], (p["protocol"],) * 2)[i]]
    parts += [EXPOSES[e][i] for e in p.get("exposes", []) if e in EXPOSES]
    return " + ".join(parts)


def gpu_note(p, zh):
    """Caveats shown under a tool: platforms it doesn't support yet, unverified GPU builds."""
    notes = []
    support = p.get("support", {})
    on = [name for key, name in PLATFORMS if key in support]
    if support and len(on) < len(PLATFORMS):
        notes.append(f"目前仅支持 {'、'.join(on)}" if zh else f"{' and '.join(on)} only for now")
    variants = [GPU.get(v, v) for v in p.get("unverifiedVariants", [])]
    if variants:
        joined = "、".join(variants) if zh else ", ".join(variants)
        notes.append(f"GPU 构建（{joined}）尚未在真实硬件上验证" if zh else f"GPU builds ({joined}) not yet verified on real hardware")
    return ("；" if zh else "; ").join(notes)


def zh_description(p):
    return ZH.get(p["id"]) or p.get("translations", {}).get("zh-CN", {}).get(p["description"])


def versions(p):
    return ", ".join(r["version"] for r in p["releases"])


def table(zh):
    if zh:
        head = "| 工具 | 用途 | 接口 | 版本 | 磁盘占用 | 许可证 |\n| --- | --- | --- | --- | --- | --- |"
    else:
        head = "| Tool | What it does | Interface | Versions | Disk | License |\n| --- | --- | --- | --- | --- | --- |"
    rows = []
    for p in packages():
        desc = zh_description(p) if zh else p["description"]
        note = gpu_note(p, zh)
        if note:
            desc += f" *{note}.*" if not zh else f"*{note}。*"
        gb = size(p)
        disk = (f"约 {gb} GB" if zh else f"~{gb} GB") if gb else "—"
        rows.append(f"| [{p['name']}]({p['upstream']}) | {desc} | {interface(p, zh)} | {versions(p)} | {disk} | {p.get('license', '—')} |")
    foot = ("每个工具都在其支持的平台（macOS Apple Silicon、Windows x64、Linux x86-64）上由 CI 测试安装并完成真实请求。"
            "磁盘占用为最新版本的环境加下载的模型，以实测最大值计。表格由 `scripts/render-catalog.py` 从 `registry/` 生成。") if zh else (
            "Every tool is installed and answers a real request in CI on each platform it supports (macOS on Apple Silicon, Windows x64, Linux x86-64). "
            "Disk is the newest release's environment plus downloaded models, the largest measured. "
            "Generated from `registry/` by `scripts/render-catalog.py`.")
    return "\n".join([head, *rows, "", foot])


def cards():
    out = []
    for p in packages():
        key = "cat-" + p["id"]
        note = gpu_note(p, False)
        gb = size(p)
        meta = [interface(p, False), "v" + versions(p).replace(", ", " · v")]
        if gb:
            meta.append(f"~{gb} GB")
        out.append(
            f'<article class="catalog-card">\n'
            f'  <div class="catalog-head"><span class="catalog-initial" aria-hidden="true">{html.escape(p["name"][0].upper())}</span>'
            f'<h3><a href="{html.escape(p["upstream"])}">{html.escape(p["name"])}</a></h3></div>\n'
            f'  <p data-i18n="{key}">{html.escape(p["description"])}</p>\n'
            + (f'  <p class="catalog-note" data-i18n="{key}-note">{html.escape(note)}.</p>\n' if note else "")
            + f'  <p class="catalog-meta">{" · ".join(html.escape(m) for m in meta)} · {html.escape(p.get("license", ""))}</p>\n'
            f"</article>"
        )
    return "\n".join(out)


def zh_strings():
    lines = []
    for p in packages():
        lines.append(f'  "cat-{p["id"]}": {json.dumps(zh_description(p), ensure_ascii=False)},')
        note = gpu_note(p, True)
        if note:
            lines.append(f'  "cat-{p["id"]}-note": {json.dumps(note + "。", ensure_ascii=False)},')
    return "\n".join(lines)


def opening(start):
    close = " -->" if start.startswith("<!--") else " */"
    return f"{start}{' ref=' + REF if REF else ''}{close}"


def recorded_ref():
    m = re.search(r"<!-- catalog:start(?: ref=(\S+))? -->", (ROOT / "README.md").read_text())
    if not m:
        sys.exit("README.md: missing <!-- catalog:start -->")
    return m.group(1)


def splice(text, start, end, body, path):
    pattern = re.compile(re.escape(start) + r"[^\n]*?(?:-->|\*/).*?" + re.escape(end), re.S)
    if not pattern.search(text):
        sys.exit(f"{path}: missing {start} ... {end}")
    return pattern.sub(lambda _: f"{opening(start)}\n{body}\n{end}", text)


def main():
    global REF
    check = "--check" in sys.argv
    if "--ref" in sys.argv:
        REF = sys.argv[sys.argv.index("--ref") + 1]
    elif check:
        REF = recorded_ref()
    missing = [p["id"] for p in packages() if not zh_description(p)]
    if missing:
        sys.exit(f"Add Chinese descriptions to scripts/render-catalog.py for: {', '.join(missing)}")
    targets = [
        (ROOT / "README.md", START, END, table(False)),
        (ROOT / "docs/CN/README.md", START, END, table(True)),
        (ROOT / "website/index.html", START, END, cards()),
        (ROOT / "website/site.js", JS_START, JS_END, zh_strings()),
    ]
    stale = []
    for path, start, end, body in targets:
        old = path.read_text()
        new = splice(old, start, end, body, path)
        if new != old:
            stale.append(path.relative_to(ROOT))
            if not check:
                path.write_text(new)
    if check and stale:
        sys.exit(f"Catalog out of date in {', '.join(map(str, stale))}; run python3 scripts/render-catalog.py")
    print("Catalog " + ("up to date" if check or not stale else f"written to {', '.join(map(str, stale))}"))


if __name__ == "__main__":
    main()
