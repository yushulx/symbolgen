#!/usr/bin/env python3
"""Sync built SymbolGen web assets from sdks/web into the codepool shared directory."""

import argparse
import hashlib
import json
import pathlib
import shutil

FILES = [
    "symbolgen.js",
    "symbolgen_bg.wasm",
    "symbolgen_glue.js",
    "symbolgen.mjs",
    "symbolgen-global.js",
    "symbolgen_synth_glue.js",
    "symbolgen_synth_bg.wasm",
    "symbolgen-synth-global.js",
]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--codepool",
        default=r"C:\Users\xiaol\Documents\code\codepool",
        help="Path to the codepool repository root",
    )
    args = parser.parse_args()
    repo = pathlib.Path(__file__).resolve().parent.parent
    src = repo / "sdks" / "web"
    dst = pathlib.Path(args.codepool) / "demos" / "shared" / "symbolgen"
    dst.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        shutil.copy2(src / name, dst / name)
    wasm_bytes = (dst / "symbolgen_bg.wasm").read_bytes()
    meta = {
        "engine": "symbolgen",
        "version": "0.4.0",
        "wasmSha256": hashlib.sha256(wasm_bytes).hexdigest(),
        "wasmBytes": len(wasm_bytes),
    }
    (dst / "version.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"Synced {len(FILES)} files to {dst}")
    print(f"wasm sha256: {meta['wasmSha256']} ({meta['wasmBytes']} bytes)")


if __name__ == "__main__":
    main()
