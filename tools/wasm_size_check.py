#!/usr/bin/env python3
"""Fail when release WebAssembly binaries exceed their size budgets."""

from __future__ import annotations

import gzip
import sys
from pathlib import Path

WEB = Path(__file__).resolve().parent.parent / "sdks" / "web"
# Budgets include the embedded Lato Regular/Bold subsets (~48 KB) and the
# ab_glyph outline rasteriser used for vector text in templates and marks.
BUDGETS = [
    ("symbolgen_bg.wasm", 1_800_000, 720_000),
    ("symbolgen_synth_bg.wasm", 1_800_000, 700_000),
]


def check(path: Path, raw_limit: int, gzip_limit: int) -> bool:
    if not path.is_file():
        print(f"missing wasm file: {path}", file=sys.stderr)
        return False
    data = path.read_bytes()
    raw = len(data)
    gz = len(gzip.compress(data, 9))
    print(f"{path.name}: {raw} bytes raw (limit {raw_limit}), {gz} bytes gzip (limit {gzip_limit})")
    ok = True
    if raw > raw_limit:
        print(f"{path.name} raw size {raw} exceeds budget {raw_limit}", file=sys.stderr)
        ok = False
    if gz > gzip_limit:
        print(f"{path.name} gzip size {gz} exceeds budget {gzip_limit}", file=sys.stderr)
        ok = False
    return ok


def main() -> int:
    if len(sys.argv) > 1:
        path = Path(sys.argv[1])
        if "synth" in path.name:
            ok = check(path, 1_800_000, 700_000)
        else:
            ok = check(path, 1_800_000, 720_000)
    else:
        ok = True
        for name, raw_limit, gzip_limit in BUDGETS:
            ok = check(WEB / name, raw_limit, gzip_limit) and ok
    if not ok:
        return 1
    print("WASM size budget OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
