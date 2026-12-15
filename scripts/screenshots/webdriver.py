"""A minimal W3C WebDriver client for tauri-driver, with no dependencies."""
import base64
import json
import time
import urllib.request

class WebDriver:
    def __init__(self, application, url="http://127.0.0.1:4444"):
        self.url = url
        caps = {"capabilities": {"alwaysMatch": {"tauri:options": {"application": str(application)}}}}
        self.session = self._call("POST", "/session", caps)["sessionId"]

    def _call(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.url + path, data=data, method=method,
                                     headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=600) as r:
                return json.loads(r.read() or b"{}").get("value")
        except urllib.error.HTTPError as e:
            raise RuntimeError(f"{method} {path}: {e.read().decode()[:500]}") from None

    def cmd(self, method, path, body=None):
        return self._call(method, f"/session/{self.session}{path}", body)

    def quit(self):
        try:
            self._call("DELETE", f"/session/{self.session}")
        except Exception:
            pass

    def js(self, script, *args):
        return self.cmd("POST", "/execute/sync", {"script": script, "args": list(args)})

    def js_async(self, script, *args):
        return self.cmd("POST", "/execute/async", {"script": script, "args": list(args)})

    def windows(self):
        return self.cmd("GET", "/window/handles")

    def switch(self, handle):
        self.cmd("POST", "/window", {"handle": handle})

    def set_size(self, width, height):
        self.cmd("POST", "/window/rect", {"width": width, "height": height})

    def screenshot(self, path):
        png = base64.b64decode(self.cmd("GET", "/screenshot"))
        with open(path, "wb") as f:
            f.write(png)
        return path

    def wait(self, script, timeout=60, interval=0.25, *args):
        """Wait until `script` (a JS expression body) returns something truthy."""
        end = time.time() + timeout
        while True:
            value = self.js(script, *args)
            if value:
                return value
            if time.time() > end:
                raise TimeoutError(f"Timed out waiting for: {script}")
            time.sleep(interval)
