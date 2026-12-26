#!/usr/bin/env bash
# The two small models that read a bill on the phone itself, without the server (PP-OCRv5 mobile by
# PaddlePaddle, Apache 2.0, 13 MB). Run it before the web app is built. With no models the app only
# misses that one setting.
set -euo pipefail
to="$(cd "$(dirname "$0")/.." && pwd)/web/static/read"
from=https://huggingface.co/PaddlePaddle
mkdir -p "$to"
get() { # name, repository, sha256
	if echo "$3  $to/$1" | sha256sum -c --status 2>/dev/null; then return; fi
	curl -fsSL --retry 2 -o "$to/$1.part" "$from/$2/resolve/main/inference.onnx"
	echo "$3  $to/$1.part" | sha256sum -c --status || { rm -f "$to/$1.part"; echo "$1: not the expected file" >&2; exit 1; }
	mv "$to/$1.part" "$to/$1"
}
get find-v5.onnx PP-OCRv5_mobile_det_onnx a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d
get letters-v5.onnx en_PP-OCRv5_mobile_rec_onnx b5f833dfc5d0eb71da397b4efa06ebeee9b431b690a47d6af40d77d8eabc557f
