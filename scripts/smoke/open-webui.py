#!/usr/bin/env python3
"""Check a local Open WebUI: it reports its version and configuration (no
sign-in, as Flint sets it up) and serves its chat page.

    python scripts/smoke/open-webui.py --base http://127.0.0.1:3000
"""
import argparse, json, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def get(path):
    with http.open(f"{args.base}{path}", timeout=120) as response:
        assert response.status == 200, (path, response.status)
        return response.read()


version = json.loads(get("/api/version"))
print("version:", version)
assert version.get("version"), version

config = json.loads(get("/api/config"))
print("name:", config.get("name"), "auth:", config.get("features", {}).get("auth"))
assert "Open WebUI" in config.get("name", ""), config
assert config.get("features", {}).get("auth") is False, config.get("features")

page = get("/").decode("utf-8", "replace")
assert "<html" in page.lower(), page[:300]
print("chat page served")
