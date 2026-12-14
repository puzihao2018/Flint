#!/usr/bin/env python3
"""Check a local SearXNG: it reports its engines, renders a search page and
answers in JSON (Flint's settings file turns that on). Engine results depend
on the outside world, so only the shape of the answers is checked.

    python scripts/smoke/searxng.py --base http://127.0.0.1:8888
"""
import argparse, json, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))

with http.open(f"{args.base}/config", timeout=60) as response:
    config = json.loads(response.read())
engines = [e["name"] for e in config["engines"] if e.get("enabled")]
print(f"{len(engines)} engines enabled")
assert len(engines) > 10, config["engines"][:3]

with http.open(f"{args.base}/search?q=flintsmoketest", timeout=120) as response:
    page = response.read().decode("utf-8", "replace")
assert response.status == 200 and "flintsmoketest" in page, page[:500]
print("search page rendered")

with http.open(f"{args.base}/search?q=flintsmoketest&format=json", timeout=120) as response:
    answer = json.loads(response.read())
assert answer.get("query") == "flintsmoketest" and isinstance(answer.get("results"), list), answer
print(f"JSON search answered ({len(answer['results'])} results)")
