#!/usr/bin/env python3
"""Run a tiny ComfyUI workflow that needs no model: make a 64x64 image and
save it, then check that the saved image is listed and can be fetched.

    python scripts/smoke/comfyui.py --base http://127.0.0.1:8188
"""
import argparse, json, time, urllib.parse, urllib.request

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def call(path, payload=None):
    data = None if payload is None else json.dumps(payload).encode()
    request = urllib.request.Request(
        f"{args.base}{path}", data=data, headers={"Content-Type": "application/json"}
    )
    with http.open(request, timeout=120) as response:
        return response.read()


stats = json.loads(call("/system_stats"))
print("ComfyUI", stats["system"]["comfyui_version"], [d.get("type") for d in stats.get("devices", [])])
assert "EmptyImage" in json.loads(call("/object_info/EmptyImage"))

workflow = {
    "1": {"class_type": "EmptyImage", "inputs": {"width": 64, "height": 64, "batch_size": 1, "color": 16753920}},
    "2": {"class_type": "SaveImage", "inputs": {"images": ["1", 0], "filename_prefix": "flint-smoke"}},
}
prompt_id = json.loads(call("/prompt", {"prompt": workflow, "client_id": "flint-smoke"}))["prompt_id"]
deadline = time.time() + 300
while True:
    history = json.loads(call(f"/history/{prompt_id}")).get(prompt_id)
    if history and history.get("outputs"):
        break
    assert time.time() < deadline, "workflow did not finish"
    time.sleep(1)
image = history["outputs"]["2"]["images"][0]
print("saved", image)
query = urllib.parse.urlencode({"filename": image["filename"], "subfolder": image["subfolder"], "type": image["type"]})
png = call(f"/view?{query}")
assert png.startswith(b"\x89PNG"), png[:16]
print(f"fetched {len(png)} bytes")
