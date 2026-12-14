#!/usr/bin/env bash
# Give the llama.cpp service a tiny model (260K parameters, ~1 MB) so CI can
# start it: the one llama.cpp's own server tests use.
set -euo pipefail
model="$RUNNER_TEMP/stories260K.gguf"
curl -fsSL --retry 8 --retry-delay 15 --retry-all-errors -o "$model" \
  https://huggingface.co/ggml-org/models/resolve/main/tinyllamas/stories260K.gguf
if command -v cygpath > /dev/null; then model=$(cygpath -w "$model"); fi
flint model "$1" "$model"
