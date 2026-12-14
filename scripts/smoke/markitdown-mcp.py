#!/usr/bin/env python3
"""Use a local MarkItDown MCP server like an agent would: initialize over
Streamable HTTP, then convert a page served here and the test PDF to Markdown.

    python scripts/smoke/markitdown-mcp.py --base http://127.0.0.1:3001/mcp tests/fixtures/hello.pdf
"""
import argparse, http.server, json, pathlib, threading, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True, help="the MCP endpoint")
parser.add_argument("file", nargs="?", help="a PDF to convert")
args = parser.parse_args()
http_client = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<html><head><title>Flint smoke</title></head><body><h1>Hello from Flint</h1><p>A <b>bold</b> claim.</p></body></html>"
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
assert "convert_to_markdown" in tools, tools


def convert(uri):
    result = rpc("tools/call", {"name": "convert_to_markdown", "arguments": {"uri": uri}})
    text = "\n".join(c.get("text", "") for c in result["content"])
    assert not result.get("isError"), text
    return text


markdown = convert(page)
print(markdown)
assert "# Hello from Flint" in markdown and "**bold**" in markdown, markdown
if args.file:
    markdown = convert(pathlib.Path(args.file).resolve().as_uri())
    print(markdown[:300])
    assert "7319" in markdown, "the PDF text is missing"
print("converted a web page and a PDF to Markdown over MCP")
