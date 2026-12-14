#!/usr/bin/env python3
"""Drive a local Playwright MCP server like an agent would: initialize over
Streamable HTTP, open a page served here, and check the page snapshot.

    python scripts/smoke/playwright-mcp.py --base http://127.0.0.1:8931/mcp
"""
import argparse, http.server, json, threading, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True, help="the MCP endpoint")
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
http_client = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<html><head><title>Flint smoke</title></head><body><h1>Hello from Flint</h1></body></html>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


server = http.server.HTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
page = f"http://127.0.0.1:{server.server_port}/"

session = None
next_id = 0


def rpc(method, params=None, notify=False):
    global session, next_id
    message = {"jsonrpc": "2.0", "method": method, "params": params or {}}
    if not notify:
        next_id += 1
        message["id"] = next_id
    headers = {
        "Content-Type": "application/json",
        "Accept": "application/json, text/event-stream",
    }
    if session:
        headers["Mcp-Session-Id"] = session
    request = urllib.request.Request(args.base, data=json.dumps(message).encode(), headers=headers)
    with http_client.open(request, timeout=300) as response:
        session = response.headers.get("Mcp-Session-Id") or session
        text = response.read().decode()
    if notify:
        return None
    if response.headers.get("Content-Type", "").startswith("text/event-stream"):
        events = [l[5:].strip() for l in text.splitlines() if l.startswith("data:")]
        replies = [json.loads(e) for e in events if e]
        text = json.dumps(next(r for r in replies if r.get("id") == message["id"]))
    reply = json.loads(text)
    assert "error" not in reply, reply
    return reply["result"]


init = rpc("initialize", {
    "protocolVersion": "2025-06-18",
    "capabilities": {},
    "clientInfo": {"name": "flint-smoke", "version": "1"},
})
print("server:", init["serverInfo"])
rpc("notifications/initialized", notify=True)
tools = [t["name"] for t in rpc("tools/list")["tools"]]
assert "browser_navigate" in tools, tools
result = rpc("tools/call", {"name": "browser_navigate", "arguments": {"url": page}})
text = "\n".join(c.get("text", "") for c in result["content"])
assert not result.get("isError"), text
# The browser loaded and rendered the page: its title comes from the HTML.
assert "Flint smoke" in text, text
print("navigated; the browser reports the page title")
rpc("tools/call", {"name": "browser_close", "arguments": {}})
