#!/usr/bin/env python3
"""Convert one PDF with a local Docling Serve and check that Markdown comes back.

    python scripts/smoke/docling.py --base http://127.0.0.1:5001 tests/fixtures/hello.pdf
"""
import argparse, json, pathlib, urllib.request, uuid

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file")
args = parser.parse_args()
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))

path = pathlib.Path(args.file)
boundary = uuid.uuid4().hex
body = b"".join([
    f"--{boundary}\r\nContent-Disposition: form-data; name=\"to_formats\"\r\n\r\nmd\r\n".encode(),
    f"--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{path.name}\"\r\n"
    "Content-Type: application/pdf\r\n\r\n".encode(),
    path.read_bytes(),
    f"\r\n--{boundary}--\r\n".encode(),
])
request = urllib.request.Request(
    args.base + "/v1/convert/file",
    data=body,
    method="POST",
    headers={"Content-Type": f"multipart/form-data; boundary={boundary}"},
)
with http.open(request, timeout=600) as response:
    result = json.loads(response.read())
markdown = (result.get("document") or {}).get("md_content") or ""
print(json.dumps({"status": result.get("status"), "errors": result.get("errors"), "markdown": markdown[:300]}, indent=2))
assert result.get("status") == "success", result.get("status")
assert markdown.strip(), "no Markdown returned"
print("converted", path.name, "to", len(markdown), "characters of Markdown")
