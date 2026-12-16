#!/usr/bin/env python3
"""Capture the README and website screenshots and the hero GIF from a real build.

Runs the desktop app on a clean data folder through tauri-driver (Linux or
Windows), installs and starts real services, and writes:

  docs/images/*.png          screenshots, English and Simplified Chinese
  docs/images/hero.gif       catalog -> install Docling -> start -> copy address
  docs/images/agent-session.txt  a real `flint` transcript for the README

Usage (Linux, from the repository root, after `npm run tauri build -- --no-bundle`):

  xvfb-run -s "-screen 0 1600x1100x24" python3 scripts/screenshots/capture.py \
      --app target/release/service-launcher --flint target/release/flint

Needs tauri-driver (`cargo install tauri-driver --locked`) and WebKitWebDriver
(`apt install webkit2gtk-driver`). `--quick` skips the real installs (and the
shots that need them) to check the script itself.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from webdriver import WebDriver  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
WIDTH, HEIGHT = 1280, 800

# A pointer drawn into the page so the GIF shows where each click lands.
POINTER_JS = """
const [selector, text] = arguments;
const el = [...document.querySelectorAll(selector)].find(
  (e) => !text || e.textContent.includes(text) || (e.title || '').includes(text)
      || (e.getAttribute('aria-label') || '').includes(text));
if (!el) return false;
el.scrollIntoView({block: 'center'});
const r = el.getBoundingClientRect();
let p = document.getElementById('__pointer');
if (!p) {
  p = document.createElement('div');
  p.id = '__pointer';
  p.style.cssText = 'position:fixed;z-index:99999;width:26px;height:26px;margin:-13px 0 0 -13px;'
    + 'border-radius:50%;background:rgba(214,150,40,.35);border:2px solid rgba(160,100,10,.9);'
    + 'pointer-events:none;transition:none';
  document.body.appendChild(p);
}
p.style.display = 'block';
p.style.left = (r.left + r.width / 2) + 'px';
p.style.top = (r.top + r.height / 2) + 'px';
return true;
"""

CLICK_JS = """
const [selector, text] = arguments;
const el = [...document.querySelectorAll(selector)].find(
  (e) => !text || e.textContent.includes(text) || (e.title || '').includes(text)
      || (e.getAttribute('aria-label') || '').includes(text));
if (!el) return false;
el.click();
return true;
"""

HIDE_POINTER_JS = "const p = document.getElementById('__pointer'); if (p) p.style.display = 'none';"


class Capture:
    def __init__(self, args):
        self.args = args
        self.out = Path(args.out)
        self.out.mkdir(parents=True, exist_ok=True)
        self.frames_dir = Path(tempfile.mkdtemp(prefix="flint-frames-"))
        self.frames = []  # (path, seconds)
        self.recording = False
        self.data = Path(tempfile.mkdtemp(prefix="flint-shots-"))
        (self.data / "preferences.json").write_text(
            json.dumps({"language": "en", "locale": "en", "checkUpdates": False}))
        self.env = dict(os.environ, FLINT_DATA_DIR=str(self.data))
        self.transcript = []

    # -- process control -------------------------------------------------
    def start(self):
        driver = shutil.which("tauri-driver") or str(Path.home() / ".cargo/bin/tauri-driver")
        self.driver = subprocess.Popen([driver], env=self.env,
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(2)
        self.d = WebDriver(Path(self.args.app).resolve())
        self.main = self.d.windows()
        # A clean data folder has no services since 0.1.19 and opens on the welcome page.
        self.d.wait("return document.querySelector('.sidebar') && "
                    "(document.querySelector('.sidebar-services button') || document.querySelector('.welcome'))", 60)
        for handle in self.main:
            self.d.switch(handle)
            if self.d.js("return !location.search.includes('tray')"):
                self.main = handle
                break
        self.d.set_size(WIDTH, HEIGHT)
        # Never touch the real clipboard; show the "copied" state only.
        self.d.js("navigator.clipboard.writeText = () => Promise.resolve();")
        time.sleep(1)

    def stop(self):
        try:
            snapshot = json.loads(self.flint("--json", "status", check=False, record=False) or "{}")
            for s in snapshot.get("services", []):
                self.flint("stop", s["config"]["id"], check=False, record=False)
        finally:
            self.d.quit()
            self.driver.terminate()

    def flint(self, *argv, check=True, record=True, timeout=3600):
        cmd = [str(Path(self.args.flint).resolve()), *argv]
        r = subprocess.run(cmd, env=self.env, capture_output=True, text=True, timeout=timeout)
        if record:
            self.transcript.append("$ flint " + " ".join(argv) + "\n" + r.stdout.rstrip())
        print("$ flint", *argv, f"-> {r.returncode}", file=sys.stderr)
        if check and r.returncode != 0:
            raise RuntimeError(f"flint {' '.join(argv)} failed:\n{r.stdout}\n{r.stderr}")
        return r.stdout

    # -- page helpers ----------------------------------------------------
    def click(self, selector, text=None, pause=0.6):
        if self.recording:
            if not self.d.js(POINTER_JS, selector, text):
                raise RuntimeError(f"Nothing to click: {selector} {text!r}")
            self.frame(0.7)
        if not self.d.js(CLICK_JS, selector, text):
            raise RuntimeError(f"Nothing to click: {selector} {text!r}")
        time.sleep(pause)
        self.d.js(HIDE_POINTER_JS)

    def frame(self, seconds):
        path = self.frames_dir / f"{len(self.frames):04d}.png"
        self.d.screenshot(path)
        self.frames.append((path, seconds))

    def shot(self, name):
        self.d.js(HIDE_POINTER_JS)
        time.sleep(0.4)
        path = self.out / f"{name}.png"
        self.d.screenshot(path)
        print("wrote", path.relative_to(ROOT) if path.is_relative_to(ROOT) else path, file=sys.stderr)

    def sid(self, recipe):
        """The ID of the first service made from a catalog package."""
        snapshot = json.loads(self.flint("--json", "status", record=False))
        return next(s["config"]["id"] for s in snapshot["services"] if s["config"].get("recipe") == recipe)

    def status_of(self, sid):
        """The engine's status for a service, read from the CLI."""
        out = self.flint("--json", "get", sid, check=False, record=False)
        try:
            return json.loads(out).get("status")
        except json.JSONDecodeError:
            return None

    def nav(self, label):
        self.click(".sidebar nav button", label, pause=0.8)

    def service(self, name):
        self.click(".sidebar-services button", name, pause=0.8)

    # -- the story -------------------------------------------------------
    def hero(self):
        """Catalog -> Docling -> install -> start -> copy address."""
        self.recording = True
        # A clean data folder opens on the welcome page (since 0.1.19).
        if self.d.js("return !!document.querySelector('.welcome')"):
            self.shot("welcome")
        self.frame(1.2)
        self.nav("App catalog")
        self.frame(1.6)
        self.shot("catalog")
        self.click(".package-card", "Docling")
        self.frame(1.6)
        self.shot("package-detail")
        self.click(".market-footer .button.primary")
        self.frame(1.0)
        docling = self.sid("docling")
        # Since 0.1.17 the catalog's Install button starts installing at once;
        # before that, the service page had its own Install button.
        if self.status_of(docling) != "installing" and self.d.js(
                "return [...document.querySelectorAll('.actions .button.primary')]"
                ".some((b) => b.textContent.includes('Install'))"):
            self.click(".actions .button.primary", "Install")
        # The install downloads about 1.5 GB; keep a few frames of progress.
        started = time.time()
        last = 0.0
        while self.status_of(docling) != "installing" and time.time() - started < 30:
            time.sleep(1)
        while True:
            status = self.status_of(docling)
            if status not in ("installing", None):
                break
            if time.time() - last > 45 and len([f for f in self.frames if f[1] == 0.9]) < 3:
                self.frame(0.9)
                last = time.time()
            if time.time() - started > 3600:
                raise TimeoutError("Docling install took over an hour")
            time.sleep(3)
        time.sleep(1)
        self.frame(1.0)
        # A switch until 0.1.16, a plain Start button since 0.1.17.
        self.click(".actions [role=switch], .actions .button.primary")
        self.frame(0.8)
        self.d.wait("return document.querySelector('.heading-status .status.running')", 900, 1)
        time.sleep(1)
        self.frame(1.6)
        self.shot("service-running")
        if self.d.js("return !!document.querySelector('.use-it')"):
            # The endpoint card at the top, Use it below it: no half-cut heading.
            self.d.js("document.querySelector('.endpoint-card').scrollIntoView({block: 'start'})")
            self.shot("use-it")
            self.d.js("document.querySelector('.endpoint-card').scrollIntoView({block: 'center'})")
            time.sleep(0.3)
        self.click(".endpoint-row .icon-button", pause=0.2)
        self.frame(2.4)
        self.recording = False

    def quick_panel(self, suffix=""):
        self.d.js("window.__TAURI_INTERNALS__.invoke('toggle_quick_controls')")
        time.sleep(1.5)
        tray = next(h for h in self.d.windows() if h != self.main)
        self.d.switch(tray)
        self.d.set_size(390, 480)
        self.d.wait("return document.querySelector('.tray-shell')", 30)
        time.sleep(1)
        self.shot("quick-panel" + suffix)
        self.d.js("window.__TAURI_INTERNALS__.invoke('toggle_quick_controls')")
        self.d.switch(self.main)

    def agents(self):
        """A real agent-style session: add Playwright MCP, start it, print its MCP entry."""
        self.flint("add-release", "playwright-mcp", "0.0.87")
        mcp = self.sid("playwright-mcp")
        self.flint("install", mcp)
        self.flint("start", mcp)
        self.flint("status")
        self.flint("mcp-config", mcp)
        time.sleep(1)
        self.service("Playwright MCP")
        self.shot("mcp-service")

    def version_switch(self):
        """Install MinerU 4.1.2, switch it to 4.0.12; Flint checks it and offers the way back."""
        # Since 0.1.19 a new data folder has no MinerU service until one is added.
        self.flint("add-release", "mineru", "4.1.2", record=False)
        self.flint("install", "mineru", record=False)
        self.flint("switch", "mineru", "4.0.12", timeout=5400)
        self.flint("versions", "mineru")
        # The switch stops the service it started for the check; wait for that.
        end = time.time() + 300
        while self.status_of("mineru") not in ("stopped", "running") and time.time() < end:
            time.sleep(2)
        self.service("MinerU")
        self.d.wait("return document.querySelector('.switch-note.done')", 60)
        # Bring the version picker, "Update available" and the switch result into view.
        self.d.js("document.querySelector('.switch-note.done').scrollIntoView({block: 'end'});")
        time.sleep(0.5)
        self.shot("version-switch")
        # Since 0.1.19: the installed versions, their size and models, with Remove.
        if self.d.js("return [...document.querySelectorAll('.text-button')].some((b) => b.textContent.includes('Manage installed versions'))"):
            self.click(".text-button", "Manage installed versions", pause=1.0)
            self.shot("manage-versions")
            self.d.js("document.querySelector('.removal-modal').dispatchEvent("
                      "new KeyboardEvent('keydown', {key: 'Escape', bubbles: true}))")
            time.sleep(0.5)
        self.d.js("document.querySelector('main').scrollTo(0, 0); window.scrollTo(0, 0);")

    def chat(self):
        """Open WebUI using a llama.cpp server (0.1.19+): connect them, then Start all."""
        model = Path(tempfile.mkdtemp(prefix="flint-model-")) / "stories260K.gguf"
        urllib.request.urlretrieve(
            "https://huggingface.co/ggml-org/models/resolve/main/tinyllamas/stories260K.gguf", model)
        self.flint("add-release", "llama-cpp", "1.1.1", record=False)
        llama = self.sid("llama-cpp")
        self.flint("model", llama, str(model), record=False)
        self.flint("install", llama, record=False)
        self.flint("add-release", "open-webui", "0.14.0", record=False)
        webui = self.sid("open-webui")
        self.flint("install", webui, record=False, timeout=5400)
        self.flint("connect", webui, llama)
        self.flint("start", "--all", timeout=1800)
        time.sleep(2)
        self.service("Open WebUI")
        self.d.wait("return document.querySelector('.heading-status .status.running')", 300, 1)
        if self.d.js("return !!document.querySelector('.connect-box')"):
            self.d.js("document.querySelector('.connect-box').scrollIntoView({block: 'center'})")
            time.sleep(0.5)
        self.shot("open-webui")
        self.d.js("document.querySelector('main').scrollTo(0, 0); window.scrollTo(0, 0);")

    def dark(self):
        """The dark theme (0.1.19+): the running Docling service and the catalog."""
        if not self.d.js("return !!document.querySelector('select option[value=dark]')") and \
                not self.d.js("return 'theme' in document.documentElement.dataset"):
            return
        self.d.js("return window.__TAURI_INTERNALS__.invoke('set_theme', {theme: 'dark'})")
        self.d.js("location.reload()")
        time.sleep(3)
        self.d.wait("return document.documentElement.dataset.theme === 'dark' && document.querySelector('.sidebar-services button')", 30)
        self.d.js("navigator.clipboard.writeText = () => Promise.resolve();")
        self.service("Docling")
        time.sleep(1)
        self.shot("service-running-dark")
        self.nav("App catalog")
        self.shot("catalog-dark")
        self.d.js("return window.__TAURI_INTERNALS__.invoke('set_theme', {theme: 'light'})")
        self.d.js("location.reload()")
        time.sleep(3)
        self.d.wait("return document.documentElement.dataset.theme !== 'dark' && document.querySelector('.sidebar-services button')", 30)
        self.d.js("navigator.clipboard.writeText = () => Promise.resolve();")

    def comfyui(self):
        """ComfyUI's catalog page: which build runs here and how much it needs."""
        self.nav("App catalog")
        if self.d.js("return [...document.querySelectorAll('.package-card')].some((c) => c.textContent.includes('ComfyUI'))"):
            self.click(".package-card", "ComfyUI", pause=1.0)
            self.shot("comfyui")

    def settings(self, suffix=""):
        self.click(".sidebar-bottom button:last-child", pause=1.0)
        # The App catalog card (signed online catalog), or the last card on builds without it.
        self.d.js("""const c = document.querySelector('.catalog-card') || [...document.querySelectorAll('.settings-card')].pop();
                     c.scrollIntoView({block: c.classList.contains('catalog-card') ? 'center' : 'end'});""")
        time.sleep(0.5)
        self.shot("settings" + suffix)
        self.d.js("document.querySelector('main').scrollTo(0, 0); window.scrollTo(0, 0);")

    def chinese(self):
        self.d.js("""return window.__TAURI_INTERNALS__.invoke('set_language',
                     {language: 'zh-CN', systemLocale: 'zh-CN'})""")
        self.d.js("location.reload()")
        time.sleep(3)
        self.d.wait("return document.documentElement.lang === 'zh-CN' && document.querySelector('.sidebar-services button')", 30)
        self.d.js("navigator.clipboard.writeText = () => Promise.resolve();")
        self.nav("应用市场")
        self.shot("catalog-zh")
        self.click(".package-card", "Docling")
        self.shot("package-detail-zh")
        if not self.args.quick:
            self.service("Docling")
            self.shot("service-running-zh")
        self.quick_panel("-zh")

    def gif(self):
        listing = self.frames_dir / "frames.txt"
        with listing.open("w") as f:
            for path, seconds in self.frames:
                f.write(f"file '{path}'\nduration {seconds}\n")
            f.write(f"file '{self.frames[-1][0]}'\n")
        target = self.out / "hero.gif"
        palette = self.frames_dir / "palette.png"
        scale = "scale=960:-1:flags=lanczos"
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", listing,
                        "-vf", f"{scale},palettegen=max_colors=128:stats_mode=diff", palette], check=True)
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", listing,
                        "-i", palette, "-lavfi",
                        f"{scale}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle",
                        "-r", "10", target], check=True)
        size = target.stat().st_size
        print(f"wrote {target} ({size / 1e6:.1f} MB)", file=sys.stderr)
        if size > 5_000_000:
            raise RuntimeError("hero.gif is over 5 MB")

    def run(self):
        self.start()
        try:
            if self.args.quick:
                self.recording = True
                self.frame(1.0)
                if self.d.js("return !!document.querySelector('.welcome')"):
                    self.shot("welcome")
                self.flint("add-release", "mineru", "4.1.2", record=False)
                self.nav("App catalog")
                self.shot("catalog")
                self.click(".package-card", "Docling")
                self.shot("package-detail")
                self.recording = False
                self.service("MinerU")
                self.shot("service-overview")
            else:
                self.hero()
                self.agents()
                self.version_switch()
                self.chat()
                self.comfyui()
            self.quick_panel()
            self.settings()
            if not self.args.quick:
                self.dark()
            self.chinese()
            if not self.args.quick:
                self.gif()
                (self.out / "agent-session.txt").write_text("\n\n".join(self.transcript) + "\n")
        finally:
            self.stop()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--app", default=str(ROOT / "target/release/service-launcher"))
    parser.add_argument("--flint", default=str(ROOT / "target/release/flint"))
    parser.add_argument("--out", default=str(ROOT / "docs/images"))
    parser.add_argument("--quick", action="store_true", help="skip the real installs")
    Capture(parser.parse_args()).run()


if __name__ == "__main__":
    main()
