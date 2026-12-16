#!/usr/bin/env python3
"""UI smoke test: drive the real Flint app and fail on broken screens.

Runs the desktop app through tauri-driver on a clean data folder, attached to
`flint serve --recipe-dir tests/ui-smoke/recipes`, whose tiny "UI Smoke
Server" (Python's web server, two releases) installs in seconds. It walks the
first-run welcome, the catalog, Install, Start, "Use it", a version switch,
removing the old version, and the dark theme. On every screen it checks:

- every stylesheet parsed completely (a rule the webview dropped, such as one
  after a merge conflict marker, fails the test);
- the controls a person needs are there, visible, inside the window and not
  covered by something else;
- nothing makes the page scroll sideways;
- every piece of text, hints included, has at least 4.5:1 contrast with its
  background (3:1 for large text), in light and dark.

Usage (Linux, after installing the app, `cargo install tauri-driver` and
`npx vite build` from the same commit, for --dist):

  xvfb-run -a -s "-screen 0 1600x1100x24" python3 scripts/ui-smoke/smoke.py \
      --app /usr/bin/service-launcher --flint /usr/bin/flint --out ui-smoke

Screenshots of every step go to --out; a failure leaves the screen it failed on.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "screenshots"))
from webdriver import WebDriver  # noqa: E402

RECIPES = ROOT / "tests" / "ui-smoke" / "recipes"
NAME = "UI Smoke Server"
WIDTH, HEIGHT = 1280, 800

# Count the top-level rules in each stylesheet's source and compare with what
# the webview kept: invalid text (a conflict marker, a stray brace) makes it
# drop the rule it sits in.
SHEETS_JS = """
const [sources, done] = arguments;
function count(css) {
  let n = 0, depth = 0, i = 0, start = true;
  while (i < css.length) {
    const c = css[i];
    if (c === '/' && css[i + 1] === '*') { const e = css.indexOf('*/', i + 2); i = e < 0 ? css.length : e + 2; continue; }
    if (c === '"' || c === "'") { i++; while (i < css.length && css[i] !== c) { if (css[i] === '\\\\') i++; i++; } i++; continue; }
    if (c === '{') { if (depth === 0) n++; depth++; }
    else if (c === '}') { depth--; }
    else if (c === ';' && depth === 0) { n++; }
    i++;
  }
  return n;
}
(() => {
  const out = [];
  for (const sheet of document.styleSheets) {
    const owner = sheet.ownerNode;
    let text = owner && owner.tagName === 'STYLE' ? owner.textContent : null;
    if (text === null && sheet.href) {
      // The webview can't fetch its own assets, so the build's CSS comes from --dist.
      text = sources[sheet.href.split('/').pop()] ?? null;
      if (text === null) { out.push(`the app's stylesheet ${sheet.href} is not in --dist; build it from the same commit`); continue; }
    }
    if (text === null) continue;
    const expected = count(text), kept = sheet.cssRules.length;
    if (kept !== expected)
      out.push(`stylesheet ${sheet.href || '<style>'}: ${expected} rules in the source, the webview kept ${kept}`);
    if (/(<<<<<<<|>>>>>>>) /.test(text)) out.push(`stylesheet ${sheet.href || '<style>'} contains a merge conflict marker`);
  }
  done(out);
})();
"""

# Checks one screen. `required` is a list of [selector, text or null, label].
SCREEN_JS = """
const [required] = arguments;
const problems = [];
const visible = (el) => {
  const s = getComputedStyle(el);
  if (s.display === 'none' || s.visibility === 'hidden' || Number(s.opacity) === 0) return 'hidden';
  el.scrollIntoView({block: 'center', inline: 'nearest'});
  const r = el.getBoundingClientRect();
  if (r.width < 4 || r.height < 4) return `${Math.round(r.width)}x${Math.round(r.height)} px`;
  if (r.right <= 0 || r.bottom <= 0 || r.left >= innerWidth || r.top >= innerHeight) return 'outside the window';
  const x = Math.min(Math.max(r.left + r.width / 2, 1), innerWidth - 1);
  const y = Math.min(Math.max(r.top + r.height / 2, 1), innerHeight - 1);
  const top = document.elementFromPoint(x, y);
  if (top && top !== el && !el.contains(top) && !top.contains(el))
    return `covered by <${top.tagName.toLowerCase()} class="${top.className}">`;
  return null;
};
for (const [selector, text, label] of required) {
  const el = [...document.querySelectorAll(selector)].find((e) => !text || e.textContent.includes(text));
  if (!el) { problems.push(`missing: ${label} (${selector}${text ? ` "${text}"` : ''})`); continue; }
  const why = visible(el);
  if (why) problems.push(`${label} is not usable: ${why}`);
}
const se = document.scrollingElement;
if (se.scrollWidth > innerWidth + 1) problems.push(`the page scrolls sideways: ${se.scrollWidth} px wide in a ${innerWidth} px window`);
for (const el of document.querySelectorAll('main, .sidebar')) {
  if (el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== 'visible')
    problems.push(`<${el.tagName.toLowerCase()} class="${el.className}"> scrolls sideways (${el.scrollWidth} > ${el.clientWidth} px)`);
}
// Contrast of every visible piece of text, hints included (WCAG AA: 4.5:1,
// 3:1 for large text; disabled controls are exempt).
const rgb = (c) => (c.match(/[\\d.]+/g) || []).map(Number);
const lum = ([r, g, b]) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b); };
const background = (el) => {
  for (let e = el; e; e = e.parentElement) {
    const c = rgb(getComputedStyle(e).backgroundColor);
    if (c.length === 3 || (c.length === 4 && c[3] > 0.9)) return c.slice(0, 3);
  }
  return [255, 255, 255];
};
const seen = new Set();
// With a dialog open, only the dialog is readable; the page behind it is dimmed.
const root = document.querySelector('.modal-backdrop .modal') || document.body;
for (const el of root.querySelectorAll('*')) {
  if (!el.getClientRects().length || el.closest('[disabled], [aria-disabled=true]')) continue;
  const text = [...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(' ').trim();
  if (!text) continue;
  const s = getComputedStyle(el);
  if (s.visibility === 'hidden' || Number(s.opacity) === 0) continue;
  const bg = background(el), c = rgb(s.color);
  const fg = c.length === 4 ? c.slice(0, 3).map((v, i) => v * c[3] + bg[i] * (1 - c[3])) : c;
  const a = lum(fg), b = lum(bg), ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  const size = parseFloat(s.fontSize), large = size >= 24 || (Number(s.fontWeight) >= 700 && size >= 18.66);
  const key = `${s.color}|${bg}`;
  if (ratio < (large ? 3 : 4.5) && !seen.has(key)) {
    seen.add(key);
    problems.push(`low contrast ${ratio.toFixed(2)}:1 (${s.color} on rgb(${bg.join(', ')})) for <${el.tagName.toLowerCase()}> "${text.slice(0, 40)}"`);
  }
}
return problems;
"""

CLICK_JS = """
const [selector, text] = arguments;
const el = [...document.querySelectorAll(selector)].find((e) => !text || e.textContent.includes(text));
if (!el || el.disabled) return false;
el.scrollIntoView({block: 'center'});
el.click();
return true;
"""

SELECT_JS = """
const [selector, text] = arguments;
const select = document.querySelector(selector);
if (!select) return false;
const option = [...select.options].find((o) => o.textContent.includes(text));
if (!option) return false;
Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(select, option.value);
select.dispatchEvent(new Event('change', {bubbles: true}));
return true;
"""


class Failed(Exception):
    pass


class Smoke:
    def __init__(self, args):
        self.args = args
        self.out = Path(args.out)
        self.out.mkdir(parents=True, exist_ok=True)
        self.data = Path(tempfile.mkdtemp(prefix="flint-ui-smoke-"))
        (self.data / "preferences.json").write_text(
            json.dumps({"language": "en", "locale": "en", "checkUpdates": False}))
        self.env = dict(os.environ, FLINT_DATA_DIR=str(self.data))
        self.problems = []
        self.css = {p.name: p.read_text() for p in Path(args.dist).glob("assets/*.css")}
        if not self.css:
            raise SystemExit(f"No stylesheets in {args.dist}/assets; run `npx vite build` first")
        self.step = 0
        self.started = time.time()

    # -- processes -------------------------------------------------------
    def flint(self, *argv, check=True):
        r = subprocess.run([self.args.flint, "--data-dir", str(self.data), *argv], env=self.env,
                           capture_output=True, text=True, timeout=600)
        if check and r.returncode != 0:
            raise Failed(f"flint {' '.join(argv)} failed:\n{r.stdout}\n{r.stderr}")
        return r.stdout

    def status(self):
        try:
            return json.loads(self.flint("--json", "get", "ui-smoke", check=False)).get("status")
        except json.JSONDecodeError:
            return None

    def start(self):
        self.serve_log = open(self.out / "serve.log", "w")
        self.serve = subprocess.Popen(
            [self.args.flint, "--data-dir", str(self.data), "serve", "--no-auto-start", "--recipe-dir", str(RECIPES)],
            env=self.env, stdin=subprocess.DEVNULL, stdout=self.serve_log, stderr=subprocess.STDOUT)
        end = time.time() + 60
        while not (self.data / "flint.sock").exists() and time.time() < end:
            time.sleep(0.2)
        driver = shutil.which("tauri-driver") or str(Path.home() / ".cargo/bin/tauri-driver")
        self.driver = subprocess.Popen([driver], env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(2)
        self.d = WebDriver(Path(self.args.app).resolve())
        self.d.wait("return document.querySelector('.sidebar') && "
                    "(document.querySelector('.welcome') || document.querySelector('.sidebar-services button'))", 60)
        for handle in self.d.windows():
            self.d.switch(handle)
            if self.d.js("return !location.search.includes('tray')"):
                break
        self.d.set_size(WIDTH, HEIGHT)
        self.prepare_page()

    def prepare_page(self):
        if self.args.inject_css:
            # Self-test: add a stylesheet to the page, as a broken build would.
            self.d.js("const s = document.createElement('style'); s.textContent = arguments[0];"
                      "document.head.appendChild(s);", Path(self.args.inject_css).read_text())
        # Never touch the real clipboard; answer confirmation boxes with yes
        # (the dialog plugin's confirm opens a native window WebDriver can't reach).
        self.d.js("navigator.clipboard.writeText = () => Promise.resolve();"
                  "window.confirm = () => Promise.resolve(true);")

    def stop(self):
        try:
            self.flint("stop", "ui-smoke", check=False)
        except Exception:
            pass
        for quit in (lambda: self.d.quit(), self.driver.terminate, self.serve.terminate):
            try:
                quit()
            except Exception:
                pass

    # -- helpers ---------------------------------------------------------
    def click(self, selector, text=None, pause=0.6):
        if not self.d.js(CLICK_JS, selector, text):
            raise Failed(f"Nothing to click: {selector} {text!r}")
        time.sleep(pause)

    def wait(self, script, what, timeout=60):
        try:
            return self.d.wait(script, timeout, 0.3)
        except TimeoutError:
            raise Failed(f"Timed out waiting for {what}") from None

    def check(self, name, required):
        """Screenshot the screen and check it; problems are collected, not raised."""
        self.step += 1
        time.sleep(0.4)
        found = list(self.d.js_async(SHEETS_JS, self.css)) + list(self.d.js(SCREEN_JS, required))
        self.d.js("document.querySelector('main')?.scrollTo(0, 0); window.scrollTo(0, 0);")
        self.d.screenshot(self.out / f"{self.step:02d}-{name}.png")
        mark = "ok" if not found else f"{len(found)} problem(s)"
        print(f"[{time.time() - self.started:5.0f}s] {name}: {mark}", flush=True)
        for p in found:
            print(f"    {p}", flush=True)
            self.problems.append(f"{name}: {p}")

    # -- the walk --------------------------------------------------------
    def welcome(self):
        self.wait("return document.querySelector('.welcome')", "the first-run welcome")
        self.check("welcome", [
            [".welcome h1", None, "welcome heading"],
            [".welcome .actions .button", "Browse", "Browse the catalog button"],
            [".sidebar nav button", "App catalog", "App catalog in the sidebar"],
        ])

    def install(self):
        self.click(".sidebar nav button", "App catalog", pause=1.0)
        self.wait(f"return [...document.querySelectorAll('.package-card')].some((c) => c.textContent.includes('{NAME}'))",
                  "the fixture in the catalog")
        self.check("catalog", [
            [".package-card", NAME, "the fixture's catalog card"],
            [".package-card", "Docling", "a built-in catalog card"],
        ])
        self.click(".package-card", NAME, pause=1.0)
        self.check("package", [[".market-footer .button.primary", "Install", "Install button"]])
        self.click(".market-footer .button.primary", "Install", pause=1.0)
        end = time.time() + 300
        while self.status() not in ("stopped", "running"):
            if time.time() > end:
                raise Failed(f"Install did not finish; status {self.status()}")
            time.sleep(1)
        self.wait("return [...document.querySelectorAll('.actions .button.primary')].some((b) => b.textContent.includes('Start'))",
                  "the Start button after install")
        self.check("installed", [
            [".actions .button.primary", "Start", "Start button"],
            ["#version-select", None, "version picker"],
            [".sidebar-services button", NAME, "the service in the sidebar"],
        ])

    def start_service(self):
        self.click(".actions .button.primary", "Start", pause=1.0)
        self.wait("return document.querySelector('.heading-status .status.running')", "the service to run", 120)
        self.wait("return document.querySelector('.use-it')", "the Use it box", 30)
        self.check("running", [
            [".heading-status .status.running", None, "running status"],
            [".endpoint-card", None, "address card"],
            [".use-it", None, "Use it box"],
            [".use-it", "Fetch the home page", "the example in Use it"],
        ])

    def switch(self):
        if not self.d.js(SELECT_JS, "#version-select", "1.16.0"):
            raise Failed("No 1.16.0 in the version picker")
        self.wait("return document.querySelector('.removal-modal')", "the switch dialog", 10)
        self.check("switch-dialog", [[".removal-modal .button.primary", "Switch", "Switch version button"]])
        self.click(".removal-modal .button.primary", "Switch", pause=1.0)
        self.wait("return document.querySelector('.switch-note.done')", "the switch to finish", 300)
        self.wait("return document.querySelector('.heading-status .status.running')", "the service to run again", 120)
        self.check("switched", [
            [".switch-note.done", None, "switch result"],
            [".text-button", "Manage installed versions", "Manage installed versions"],
        ])

    def remove_version(self):
        self.click(".text-button", "Manage installed versions", pause=1.0)
        self.wait("return document.querySelector('.version-manage li')", "the installed versions", 10)
        self.check("versions", [
            [".version-manage li", "1.16.0", "the version in use"],
            [".version-manage li", "1.17.0", "the version kept for switching back"],
        ])
        if not self.d.js("""const li = [...document.querySelectorAll('.version-manage li')].find((l) => l.textContent.includes('1.17.0'));
                            const b = li && [...li.querySelectorAll('button')].find((b) => b.textContent.includes('Remove'));
                            if (!b || b.disabled) return false; b.click(); return true;"""):
            raise Failed("No Remove button for 1.17.0")
        self.wait("return ![...document.querySelectorAll('.version-manage li')].some((l) => l.textContent.includes('1.17.0'))",
                  "1.17.0 to be removed", 60)
        runtimes = self.flint("runtime", "ls")
        if "1.17.0" in runtimes:
            self.problems.append(f"remove: 1.17.0 is still installed:\n{runtimes}")
        self.check("removed", [[".version-manage li", "1.16.0", "the version in use"]])
        self.d.js("document.querySelector('.removal-modal').dispatchEvent("
                  "new KeyboardEvent('keydown', {key: 'Escape', bubbles: true}))")
        self.wait("return !document.querySelector('.removal-modal')", "the versions dialog to close", 10)
        # Never offer to switch back to a version that is gone.
        offers = self.d.js("return [...document.querySelectorAll('.switch-note button')].map((b) => b.textContent)")
        print("    switch offers after removing 1.17.0:", offers, flush=True)
        if any("Switch back to 1.17.0" in o for o in offers):
            self.problems.append(f"removed: still offers to switch back to the removed 1.17.0: {offers}")

    def dark(self):
        self.d.js("return window.__TAURI_INTERNALS__.invoke('set_theme', {theme: 'dark'})")
        self.d.js("location.reload()")
        time.sleep(2)
        self.wait("return document.documentElement.dataset.theme === 'dark' && document.querySelector('.sidebar-services button')",
                  "the dark theme", 30)
        self.prepare_page()
        dark = self.d.js("""const c = (getComputedStyle(document.body).backgroundColor.match(/[\\d.]+/g) || []).map(Number);
                            return c.length >= 3 && (c[0] + c[1] + c[2]) / 3 < 80;""")
        if not dark:
            self.problems.append("dark: the page background is not dark")
        self.click(".sidebar-services button", NAME, pause=1.0)
        self.check("dark-service", [
            [".heading-status .status.running", None, "running status"],
            [".use-it", None, "Use it box"],
        ])
        self.click(".sidebar nav button", "App catalog", pause=1.0)
        self.check("dark-catalog", [[".package-card", NAME, "the fixture's catalog card"]])
        self.d.js("return window.__TAURI_INTERNALS__.invoke('set_theme', {theme: 'system'})")

    def run(self):
        self.start()
        try:
            self.welcome()
            self.install()
            self.start_service()
            self.switch()
            self.remove_version()
            self.dark()
        except Failed as e:
            self.problems.append(str(e))
            try:
                self.d.screenshot(self.out / "failed.png")
            except Exception:
                pass
        finally:
            self.stop()
        took = time.time() - self.started
        if self.problems:
            print(f"\nUI smoke test FAILED after {took:.0f} s:", file=sys.stderr)
            for p in self.problems:
                print(f"::error::{p}" if os.environ.get("GITHUB_ACTIONS") else f"- {p}", file=sys.stderr)
            return 1
        print(f"\nUI smoke test passed in {took:.0f} s ({self.step} screens).")
        return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--app", default="/usr/bin/service-launcher")
    parser.add_argument("--flint", default="/usr/bin/flint")
    parser.add_argument("--out", default="ui-smoke")
    parser.add_argument("--dist", default=str(ROOT / "dist"), help="the app's web build (npx vite build)")
    parser.add_argument("--inject-css", help="self-test: add this stylesheet to the page; the test should fail")
    sys.exit(Smoke(parser.parse_args()).run())


if __name__ == "__main__":
    main()
