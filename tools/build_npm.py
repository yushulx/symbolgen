#!/usr/bin/env python3
"""Build the SymbolGen WebAssembly bindings and assemble the publishable npm package.

Outputs (default ``dist/npm``) is a self-contained package directory that can be published with
``npm publish dist/npm --access public`` (scoped package ``@yushulx/symbolgen``):

    cargo build -p symbolgen-wasm      --target wasm32-unknown-unknown --profile wasm
    cargo build -p symbolgen-synth-wasm --target wasm32-unknown-unknown --profile wasm
    wasm-bindgen --target web        --out-dir sdks/web --out-name symbolgen ...
    wasm-bindgen --target no-modules --out-dir <tmp>     --out-name symbolgen ... -> symbolgen_glue.js
    wasm-bindgen --target web        --out-dir sdks/web --out-name symbolgen_synth ...
    wasm-bindgen --target no-modules --out-dir <tmp>     --out-name symbolgen_synth ... -> symbolgen_synth_glue.js
    copy sdks/web runtime files + package.json + README + licences into dist/npm

Usage (from the repository root):

    python tools/build_npm.py
    python tools/build_npm.py --skip-build        # assemble from the existing sdks/web artifacts
    python tools/build_npm.py --out dist/npm

Publish (after ``npm login``):

    npm publish dist/npm --access public
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEB = ROOT / "sdks" / "web"

# Files copied into the npm package. Relative paths are looked up in sdks/web first and then in
# the repository root (README, licences). Keep in sync with package.json "files".
PACKAGE_FILES = (
    "package.json",
    "README.md",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "NOTICE",
    "LICENSES/BWIPP-MIT.txt",
    "LICENSES/OCR-B-OFL.txt",
    "LICENSES/Lato-OFL.txt",
    "symbolgen.js",
    "symbolgen.mjs",
    "symbolgen.node.mjs",
    "symbolgen-global.js",
    "symbolgen_glue.js",
    "symbolgen.d.ts",
    "symbolgen.d.mts",
    "symbolgen_bg.wasm",
    "symbolgen_bg.wasm.d.ts",
    "symbolgen-synth.mjs",
    "symbolgen-synth.node.mjs",
    "symbolgen-synth-global.js",
    "symbolgen-synth.d.mts",
    "symbolgen_synth.js",
    "symbolgen_synth_glue.js",
    "symbolgen_synth.d.ts",
    "symbolgen_synth_bg.wasm",
    "symbolgen_synth_bg.wasm.d.ts",
)


def workspace_version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"', text)
    if not match:
        raise SystemExit("could not read [workspace.package] version from Cargo.toml")
    return match.group(1)


def find_tool(name: str, env_var: str) -> str:
    override = os.environ.get(env_var)
    if override:
        return override
    candidates = [name]
    if os.name == "nt":
        candidates.insert(0, name + ".exe")
    for candidate in candidates:
        found = shutil.which(candidate)
        if found:
            return found
    for candidate in candidates:
        path = Path.home() / ".cargo" / "bin" / candidate
        if path.is_file():
            return str(path)
    raise SystemExit(
        f"missing required tool `{name}`; install it or set {env_var} to its full path"
    )


def run(cmd: list[str], env: dict[str, str]) -> None:
    print("+ " + " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)


def build_bindings() -> None:
    cargo = find_tool("cargo", "CARGO")
    wasm_bindgen = find_tool("wasm-bindgen", "WASM_BINDGEN")

    env = os.environ.copy()
    bin_dir = str(Path(cargo).resolve().parent)
    env["PATH"] = bin_dir + os.pathsep + env.get("PATH", "")

    target_dir = ROOT / "target" / "wasm32-unknown-unknown" / "wasm"
    base_wasm = target_dir / "symbolgen_wasm.wasm"
    synth_wasm = target_dir / "symbolgen_synth_wasm.wasm"

    run(
        [
            cargo,
            "build",
            "-p",
            "symbolgen-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm",
        ],
        env,
    )
    run(
        [
            cargo,
            "build",
            "-p",
            "symbolgen-synth-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm",
        ],
        env,
    )

    with tempfile.TemporaryDirectory(prefix="symbolgen-bindgen-") as tmp:
        tmp_path = Path(tmp)

        # Base module: ESM glue (--target web) into sdks/web, classic/worker glue (no-modules).
        run(
            [
                wasm_bindgen,
                "--target",
                "web",
                "--out-dir",
                str(WEB),
                "--out-name",
                "symbolgen",
                str(base_wasm),
            ],
            env,
        )
        nm_base = tmp_path / "nm-base"
        nm_base.mkdir()
        run(
            [
                wasm_bindgen,
                "--target",
                "no-modules",
                "--out-dir",
                str(nm_base),
                "--out-name",
                "symbolgen",
                str(base_wasm),
            ],
            env,
        )
        shutil.copy2(nm_base / "symbolgen.js", WEB / "symbolgen_glue.js")

        # Synth module: ESM glue (used by symbolgen-synth.mjs / Node entry) into sdks/web,
        # no-modules glue + shared wasm for the classic wrapper and the browser worker pool.
        run(
            [
                wasm_bindgen,
                "--target",
                "web",
                "--out-dir",
                str(WEB),
                "--out-name",
                "symbolgen_synth",
                str(synth_wasm),
            ],
            env,
        )
        nm_synth = tmp_path / "nm-synth"
        nm_synth.mkdir()
        run(
            [
                wasm_bindgen,
                "--target",
                "no-modules",
                "--out-dir",
                str(nm_synth),
                "--out-name",
                "symbolgen_synth",
                str(synth_wasm),
            ],
            env,
        )
        shutil.copy2(nm_synth / "symbolgen_synth.js", WEB / "symbolgen_synth_glue.js")
        shutil.copy2(nm_synth / "symbolgen_synth_bg.wasm", WEB / "symbolgen_synth_bg.wasm")


def validate_manifest(pkg: dict) -> None:
    listed = set(pkg.get("files", []))
    for name in PACKAGE_FILES:
        if name == "package.json":
            continue
        if name not in listed:
            raise SystemExit(f"sdks/web/package.json `files` is missing {name!r}")


def assemble(out_dir: Path, version: str) -> None:
    pkg_path = WEB / "package.json"
    pkg = json.loads(pkg_path.read_text(encoding="utf-8"))
    pkg_version = pkg.get("version")
    if pkg_version != version:
        raise SystemExit(
            f"sdks/web/package.json version {pkg_version!r} does not match workspace version "
            f"{version!r}; update both before publishing"
        )
    validate_manifest(pkg)

    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True)

    copied = []
    for name in PACKAGE_FILES:
        if name == "package.json":
            continue
        src = WEB / name
        if not src.is_file():
            src = ROOT / name
        if not src.is_file():
            raise SystemExit(f"missing npm package file: {name}")
        dest = out_dir / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dest)
        copied.append(dest)

    pkg["version"] = version
    (out_dir / "package.json").write_text(
        json.dumps(pkg, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n"
    )

    total = sum(path.stat().st_size for path in copied) + (out_dir / "package.json").stat().st_size
    print(f"assembled {out_dir} ({len(copied) + 1} files, {total} bytes, version {version})")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", default=str(ROOT / "dist" / "npm"), help="output package directory")
    parser.add_argument("--skip-build", action="store_true", help="skip cargo / wasm-bindgen and reuse sdks/web")
    args = parser.parse_args(argv)

    version = workspace_version()
    if not args.skip_build:
        build_bindings()
    assemble(Path(args.out).resolve(), version)
    print(f"publish with: npm publish {args.out} --access public")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
