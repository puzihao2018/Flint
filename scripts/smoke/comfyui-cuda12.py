#!/usr/bin/env python3
"""Check an installed ComfyUI NVIDIA build without a GPU: its PyTorch is a
CUDA 12 build and imports.

    python scripts/smoke/comfyui-cuda12.py --runtime <runtime folder>
"""
import argparse, pathlib, subprocess, sys

parser = argparse.ArgumentParser()
parser.add_argument("--runtime", required=True)
args = parser.parse_args()
env = pathlib.Path(args.runtime) / "env"
python = env / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
check = (
    "import torch, torchvision\n"
    "print('torch', torch.__version__, 'cuda', torch.version.cuda)\n"
    "assert torch.version.cuda and torch.version.cuda.startswith('12'), torch.version.cuda\n"
    "print('GPU here:', torch.cuda.is_available())\n"
)
subprocess.run([str(python), "-c", check], check=True)
