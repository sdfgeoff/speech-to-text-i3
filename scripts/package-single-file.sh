#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="${1:-target/release/speech_to_text_tray}"
MODEL_PATH="${2:-models/ggml-small.en.bin}"
OUT_PATH="${3:-target/release/speech_to_text_tray.single}"

if [[ ! -f "$BIN_PATH" ]]; then
  echo "missing binary: $BIN_PATH" >&2
  exit 1
fi
if [[ ! -f "$MODEL_PATH" && ! -d "$MODEL_PATH" ]]; then
  echo "missing model payload: $MODEL_PATH" >&2
  exit 1
fi

TMP_OUT="${OUT_PATH}.tmp.$$"
TMP_PAYLOAD="${OUT_PATH}.payload.tmp.$$"

cp "$BIN_PATH" "$TMP_OUT"
python3 - "$MODEL_PATH" "$TMP_PAYLOAD" <<'PY'
import struct
import sys
from pathlib import Path

source = Path(sys.argv[1])
out = Path(sys.argv[2])

if source.is_file():
    out.write_bytes(source.read_bytes())
elif source.is_dir():
    with out.open("wb") as f:
        f.write(b"STTDIR1\0")
        for path in sorted(p for p in source.rglob("*") if p.is_file()):
            rel = path.relative_to(source).as_posix().encode("utf-8")
            data = path.read_bytes()
            f.write(struct.pack("<I", len(rel)))
            f.write(struct.pack("<Q", len(data)))
            f.write(rel)
            f.write(data)
else:
    raise SystemExit(f"unsupported payload source: {source}")
PY
cat "$TMP_PAYLOAD" >> "$TMP_OUT"

PAYLOAD_SIZE=$(stat -c%s "$TMP_PAYLOAD")
PAYLOAD_KIND=1
if [[ -d "$MODEL_PATH" ]]; then
  PAYLOAD_KIND=2
fi
python3 - "$TMP_OUT" "$PAYLOAD_SIZE" "$PAYLOAD_KIND" <<'PY'
import struct
import sys

out_path = sys.argv[1]
payload_size = int(sys.argv[2])
payload_kind = int(sys.argv[3])
magic = b"STTPAYL2"
footer = magic + bytes([payload_kind]) + (b"\0" * 7) + struct.pack("<Q", payload_size)
with open(out_path, "ab") as f:
    f.write(footer)
PY

chmod +x "$TMP_OUT"
mv -f "$TMP_OUT" "$OUT_PATH"
rm -f "$TMP_PAYLOAD"
echo "packaged single-file binary: $OUT_PATH"
