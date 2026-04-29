#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="${1:-target/release/speech_to_text_tray}"
MODEL_PATH="${2:-models/ggml-medium.en.bin}"
OUT_PATH="${3:-target/release/speech_to_text_tray.single}"

if [[ ! -f "$BIN_PATH" ]]; then
  echo "missing binary: $BIN_PATH" >&2
  exit 1
fi
if [[ ! -f "$MODEL_PATH" ]]; then
  echo "missing model: $MODEL_PATH" >&2
  exit 1
fi

cp "$BIN_PATH" "$OUT_PATH"
cat "$MODEL_PATH" >> "$OUT_PATH"

MODEL_SIZE=$(stat -c%s "$MODEL_PATH")
python3 - "$OUT_PATH" "$MODEL_SIZE" <<'PY'
import struct
import sys

out_path = sys.argv[1]
model_size = int(sys.argv[2])
magic = b"STTMODL1"
footer = magic + struct.pack("<Q", model_size)
with open(out_path, "ab") as f:
    f.write(footer)
PY

chmod +x "$OUT_PATH"
echo "packaged single-file binary: $OUT_PATH"
