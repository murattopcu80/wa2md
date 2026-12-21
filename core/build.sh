#!/usr/bin/env bash
# Build the masking core to WebAssembly and copy it to wa2md_assets/wa2md_core.wasm (the committed module that the
# Python tool and the browser tab load). The build is reproducible: pinned toolchain (rust-toolchain.toml), locked
# dependencies (Cargo.lock), remapped source paths, one codegen unit, symbol hashes independent of the build machine.
# CI rebuilds it and compares the bytes.
# Usage: core/build.sh            build and copy
#        core/build.sh --check    build and compare with the committed module (exit 1 and both sha256 when different)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
out="$root/wa2md_assets/wa2md_core.wasm"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
sep=$'\x1f'

# 8 MB of wasm stack (the default is 1 MB); paths of the build machine never reach the module
flags="-Clink-arg=-zstack-size=8388608"
flags+="${sep}--remap-path-prefix=${root}=/wa2md"
flags+="${sep}--remap-path-prefix=${cargo_home}=/cargo"
flags+="${sep}--remap-path-prefix=${rustup_home}=/rustup"

# A target folder of its own (the wrapper below changes what cargo's fingerprints do not see), and symbol hashes that
# do not depend on the platform of the build machine (tools/rustc-stable-metadata.sh says why).
cd "$here"
CARGO_ENCODED_RUSTFLAGS="$flags" RUSTC_WRAPPER="$here/tools/rustc-stable-metadata.sh" \
    cargo build --release --locked --lib --target wasm32-unknown-unknown --target-dir "$here/target/module"
built="$here/target/module/wasm32-unknown-unknown/release/wa2md_core.wasm"

sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

if [ "${1:-}" = "--check" ]; then
    a="$(sha "$built")"
    b="$(sha "$out")"
    if [ "$a" != "$b" ]; then
        echo "wa2md_core.wasm differs from the build: built sha256=$a committed sha256=$b" >&2
        exit 1
    fi
    echo "wa2md_core.wasm matches the build: sha256=$a"
    exit 0
fi
cp "$built" "$out"
echo "wrote $out: $(wc -c < "$out" | tr -d ' ') bytes sha256=$(sha "$out")"
