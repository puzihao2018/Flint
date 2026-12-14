#!/usr/bin/env python3
"""Store and query vectors in a local Chroma: create a collection, add two
documents with their own embeddings (no model download), and check that the
nearest one comes back.

    python scripts/smoke/chroma.py --base http://127.0.0.1:8000
"""
import argparse, json, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))
root = f"{args.base}/api/v2/tenants/default_tenant/databases/default_database/collections"


def post(url, payload):
    request = urllib.request.Request(
        url, data=json.dumps(payload).encode(), method="POST",
        headers={"Content-Type": "application/json"},
    )
    with http.open(request, timeout=120) as response:
        return json.loads(response.read() or b"null")


collection = post(root, {"name": "flint-smoke", "get_or_create": True})
url = f"{root}/{collection['id']}"
post(f"{url}/add", {
    "ids": ["apple", "banana"],
    "embeddings": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    "documents": ["An apple is red.", "A banana is yellow."],
})
result = post(f"{url}/query", {"query_embeddings": [[0.9, 0.1, 0.0]], "n_results": 1})
print("nearest:", result["ids"], result["documents"])
assert result["ids"] == [["apple"]], result
