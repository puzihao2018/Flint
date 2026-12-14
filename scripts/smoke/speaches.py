#!/usr/bin/env python3
"""Transcribe a short recording with a local Speaches server: download the
smallest Whisper model through its API, then call the OpenAI-compatible
transcription endpoint and check that words come back.

    python scripts/smoke/speaches.py --base http://127.0.0.1:8000
"""
import argparse, json, urllib.parse, urllib.request, uuid

MODEL = "Systran/faster-whisper-tiny.en"
# A few seconds of speech from Speaches' own repository (MIT).
AUDIO = "https://raw.githubusercontent.com/speaches-ai/speaches/v0.8.3/audio.wav"

parser = argparse.ArgumentParser()
parser.add_argument("--base", required=True)
parser.add_argument("file", nargs="?", help="ignored; the smoke job passes a test file")
args = parser.parse_args()
local = urllib.request.build_opener(urllib.request.ProxyHandler({}))

with urllib.request.urlopen(AUDIO, timeout=120) as response:
    audio = response.read()

# Models are downloaded through the API, into the service's cache.
request = urllib.request.Request(
    f"{args.base}/v1/models/{urllib.parse.quote(MODEL)}", method="POST"
)
with local.open(request, timeout=900) as response:
    print("model:", response.status)

boundary = uuid.uuid4().hex
body = b"".join([
    f"--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{MODEL}\r\n".encode(),
    f"--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n"
    "Content-Type: audio/wav\r\n\r\n".encode(),
    audio,
    f"\r\n--{boundary}--\r\n".encode(),
])
request = urllib.request.Request(
    args.base + "/v1/audio/transcriptions",
    data=body,
    method="POST",
    headers={"Content-Type": f"multipart/form-data; boundary={boundary}"},
)
with local.open(request, timeout=900) as response:
    result = json.loads(response.read())
text = result.get("text", "").strip()
print("transcript:", text)
# Upstream's audio.wav says "Hello, world."
assert "hello" in text.lower() and "world" in text.lower(), result
