#!/usr/bin/env python3
"""Ask a local llama.cpp server for a short completion, natively and through
its OpenAI-compatible API.

    python scripts/smoke/llama-cpp.py --base http://127.0.0.1:8080
"""
import argparse, json, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def post(path, payload):
    request = urllib.request.Request(
        args.base + path,
        data=json.dumps(payload).encode(),
        method="POST",
        headers={"Content-Type": "application/json"},
    )
    with http.open(request, timeout=300) as response:
        return json.loads(response.read())


native = post("/completion", {"prompt": "Once upon a time", "n_predict": 16})
assert native.get("content"), native
completion = post(
    "/v1/completions", {"prompt": "Once upon a time", "max_tokens": 16}
)
text = completion["choices"][0]["text"]
assert text, completion
print("completion:", repr(native["content"][:80]), "|", repr(text[:80]))
