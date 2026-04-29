#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="${1:-target/release/speech_to_text_tray}"
MODEL_PATH="${2:-models/ggml-medium.en-q5_0.bin}"
OUT_PATH="${3:-target/release/speech_to_text_tray.single}"

if [[ ! -f "$BIN_PATH" ]]; then
  echo "missing binary: $BIN_PATH" >&2
  exit 1
fi
if [[ ! -f "$MODEL_PATH" ]]; then
  echo "missing model: $MODEL_PATH" >&2
  exit 1
fi

TMP_OUT="${OUT_PATH}.tmp.$$"

cp "$BIN_PATH" "$TMP_OUT"
cat "$MODEL_PATH" >> "$TMP_OUT"

MODEL_SIZE=$(stat -c%s "$MODEL_PATH")
python3 - "$TMP_OUT" "$MODEL_SIZE" <<'PY'
import struct
import sys

out_path = sys.argv[1]
model_size = int(sys.argv[2])
magic = b"STTMODL1"
footer = magic + struct.pack("<Q", model_size)
with open(out_path, "ab") as f:
    f.write(footer)
PY

chmod +x "$TMP_OUT"
mv -f "$TMP_OUT" "$OUT_PATH"
echo "packaged single-file binary: $OUT_PATH"
