#!/usr/bin/env python3
"""Build deterministic SymbolGen release archives and SHA256SUMS.txt.

The archive names and layouts produced here are the ones referenced by the download links in
``docs/README.md`` and the platform guides under ``docs/platforms/``:

    symbolgen-windows-x64.zip
    symbolgen-linux-x64.tar.gz
    symbolgen-macos-arm64.tar.gz
    symbolgen-macos-x64.tar.gz
    symbolgen-ios.tar.gz
    symbolgen-android.tar.gz
    symbolgen-web.tar.gz
    SHA256SUMS.txt

Usage (from the repository root):

    python tools/package_release.py build --kind windows --target x86_64-pc-windows-msvc \
        --profile release --asset symbolgen-windows-x64.zip --dest dist
    python tools/package_release.py build --kind android --jni-dir jniLibs \
        --asset symbolgen-android.tar.gz --dest dist
    python tools/package_release.py build --kind web --asset symbolgen-web.tar.gz --dest dist
    python tools/package_release.py checksums --dest dist
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import sys
import tarfile
import zipfile
from pathlib import Path

FIXED_ZIP_TIME = (2020, 1, 1, 0, 0, 0)
FIXED_EPOCH = 0

COMMON_FILES = (
    "README.md",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "NOTICE",
    "LICENSES/BWIPP-MIT.txt",
    "LICENSES/OCR-B-OFL.txt",
    "LICENSES/Lato-OFL.txt",
)
WEB_FILES = (
    "symbolgen.js",
    "symbolgen_bg.wasm",
    "symbolgen.mjs",
    "symbolgen.node.mjs",
    "symbolgen-global.js",
    "symbolgen_glue.js",
    "symbolgen.d.ts",
    "symbolgen.d.mts",
    "symbolgen_bg.wasm.d.ts",
    "symbolgen_synth_bg.wasm",
    "symbolgen_synth.js",
    "symbolgen_synth_glue.js",
    "symbolgen-synth.mjs",
    "symbolgen-synth.node.mjs",
    "symbolgen-synth-global.js",
    "symbolgen-synth.d.mts",
    "symbolgen_synth.d.ts",
    "symbolgen_synth_bg.wasm.d.ts",
    "package.json",
)
ANDROID_ABIS = ("arm64-v8a", "armeabi-v7a", "x86_64")


def target_dir(root: Path, target: str, profile: str) -> Path:
    profile_dir = "debug" if profile == "debug" else "release"
    if target in ("", "host"):
        return root / "target" / profile_dir
    return root / "target" / target / profile_dir


def require(path: Path, label: str) -> Path:
    if not path.is_file():
        raise SystemExit(f"missing {label}: {path}")
    return path


def collect_files(args: argparse.Namespace) -> list[tuple[str, Path]]:
    root = Path(args.root).resolve()
    files: list[tuple[str, Path]] = []

    if args.kind == "web":
        web = root / "sdks" / "web"
        for name in WEB_FILES:
            files.append((name, require(web / name, "web artifact")))
    elif args.kind == "android":
        if not args.jni_dir:
            raise SystemExit("--jni-dir is required for --kind android")
        jni = Path(args.jni_dir).resolve()
        for abi in ANDROID_ABIS:
            path = require(jni / abi / "libsymbolgen.so", f"Android library for {abi}")
            files.append((f"jniLibs/{abi}/libsymbolgen.so", path))
        for java_name in ("SymbolGen.java", "SymbolGenSynth.java"):
            java = root / "sdks" / "android" / "java" / "com" / "symbolgen" / java_name
            files.append((f"java/com/symbolgen/{java_name}", require(java, "Android Java wrapper")))
    else:
        header = root / "crates" / "symbolgen-ffi" / "include" / "symbolgen.h"
        files.append(("include/symbolgen.h", require(header, "C header")))
        lib_dir = target_dir(root, args.target or "", args.profile)
        if args.kind == "windows":
            for name in ("symbolgen.dll", "symbolgen.dll.lib", "symbolgen.lib"):
                files.append((f"lib/{name}", require(lib_dir / name, f"Windows library {name}")))
        elif args.kind == "linux":
            for name in ("libsymbolgen.so", "libsymbolgen.a"):
                files.append((f"lib/{name}", require(lib_dir / name, f"Linux library {name}")))
        elif args.kind == "macos":
            for name in ("libsymbolgen.dylib", "libsymbolgen.a"):
                files.append((f"lib/{name}", require(lib_dir / name, f"macOS library {name}")))
        elif args.kind == "ios":
            files.append(("lib/libsymbolgen.a", require(lib_dir / "libsymbolgen.a", "iOS static library")))
        else:
            raise SystemExit(f"unknown --kind: {args.kind}")

    for name in COMMON_FILES:
        path = root / name
        if path.is_file():
            files.append((name, path))

    files.sort(key=lambda item: item[0])
    return files


def write_zip(dest: Path, files: list[tuple[str, Path]]) -> None:
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for arcname, src in files:
            executable = arcname.endswith((".so", ".dylib"))
            info = zipfile.ZipInfo(arcname, date_time=FIXED_ZIP_TIME)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3
            info.external_attr = (0o755 if executable else 0o644) << 16
            zf.writestr(info, src.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)


def write_tar_gz(dest: Path, files: list[tuple[str, Path]]) -> None:
    tar_buffer = io.BytesIO()
    with tarfile.open(fileobj=tar_buffer, mode="w") as tf:
        for arcname, src in files:
            data = src.read_bytes()
            info = tarfile.TarInfo(arcname)
            info.size = len(data)
            info.mtime = FIXED_EPOCH
            info.mode = 0o755 if arcname.endswith((".so", ".dylib")) else 0o644
            info.uid = 0
            info.gid = 0
            info.uname = "root"
            info.gname = "root"
            tf.addfile(info, io.BytesIO(data))
    with open(dest, "wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=9) as gz:
            gz.write(tar_buffer.getvalue())


def cmd_build(args: argparse.Namespace) -> int:
    files = collect_files(args)
    dest_dir = Path(args.dest).resolve()
    dest_dir.mkdir(parents=True, exist_ok=True)
    asset = Path(args.asset).name
    if not (asset.endswith(".zip") or asset.endswith(".tar.gz")):
        raise SystemExit("--asset must end with .zip or .tar.gz")
    dest = dest_dir / asset
    if asset.endswith(".zip"):
        write_zip(dest, files)
    else:
        write_tar_gz(dest, files)
    digest = hashlib.sha256(dest.read_bytes()).hexdigest()
    print(f"packaged {dest} ({len(files)} files, {dest.stat().st_size} bytes, sha256 {digest})")
    return 0


def cmd_checksums(args: argparse.Namespace) -> int:
    dest_dir = Path(args.dest).resolve()
    if not dest_dir.is_dir():
        raise SystemExit(f"missing dist directory: {dest_dir}")
    archives = sorted(
        p for p in dest_dir.iterdir() if p.is_file() and p.name != "SHA256SUMS.txt" and not p.name.startswith(".")
    )
    if not archives:
        raise SystemExit(f"no release archives found in {dest_dir}")
    lines = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}" for p in archives]
    out = dest_dir / "SHA256SUMS.txt"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(out.read_text(encoding="utf-8"), end="")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    build = sub.add_parser("build", help="package one release archive")
    build.add_argument("--kind", required=True, choices=["windows", "linux", "macos", "ios", "android", "web"])
    build.add_argument("--target", default="", help="Rust target triple used for cargo build, or 'host'")
    build.add_argument("--profile", default="release", choices=["release", "debug"])
    build.add_argument("--asset", required=True, help="output archive filename inside --dest")
    build.add_argument("--dest", default="dist", help="output directory (default: dist)")
    build.add_argument("--jni-dir", default="", help="cargo-ndk output directory containing ABI folders")
    build.add_argument("--root", default=".", help="repository root (default: current directory)")
    build.set_defaults(func=cmd_build)

    sums = sub.add_parser("checksums", help="write SHA256SUMS.txt for all archives in --dest")
    sums.add_argument("--dest", default="dist", help="directory containing release archives")
    sums.set_defaults(func=cmd_checksums)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
