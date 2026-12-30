#!/usr/bin/env python3
"""Fail when the release WebAssembly binary exceeds the size budget."""

from __future__ import annotations

import gzip
import sys
from pathlib import Path

RAW_LIMIT = 1_600_000
GZIP_LIMIT = 600_000
DEFAULT_WASM = Path(__file__).resolve().parent.parent / "sdks" / "web" / "symbolgen_bg.wasm"


def main() -> int:
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_WASM
    if not path.is_file():
        print(f"missing wasm file: {path}", file=sys.stderr)
        return 1
    data = path.read_bytes()
    raw = len(data)
    gz = len(gzip.compress(data, 9))
    print(f"{path.name}: {raw} bytes raw (limit {RAW_LIMIT}), {gz} bytes gzip (limit {GZIP_LIMIT})")
    if raw > RAW_LIMIT:
        print(f"wasm raw size {raw} exceeds budget {RAW_LIMIT}", file=sys.stderr)
        return 1
    if gz > GZIP_LIMIT:
        print(f"wasm gzip size {gz} exceeds budget {GZIP_LIMIT}", file=sys.stderr)
        return 1
    print("WASM size budget OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
