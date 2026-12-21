#!/usr/bin/env bash
# rustc wrapper of core/build.sh (RUSTC_WRAPPER): makes the module independent of the build machine's own platform.
# Cargo derives `-C metadata` of every crate from `rustc -vV`, which names the HOST platform (x86_64 Linux, arm64
# macOS, ...). That value goes into the hash at the end of every symbol name, and rustc orders functions by symbol
# name, so the same source gave the same module with some functions in another order on another host. Here the value
# is replaced by the crate's name and version for the wasm build; nothing else is changed.
set -euo pipefail
rustc="$1"
shift
wasm=0
for a in "$@"; do
    if [ "$a" = "wasm32-unknown-unknown" ] || [ "$a" = "--target=wasm32-unknown-unknown" ]; then wasm=1; fi
done
args=()
prev=""
for a in "$@"; do
    if [ "$wasm" = 1 ] && [ -n "${CARGO_PKG_NAME:-}" ]; then
        if [ "$prev" = "-C" ] && [[ "$a" == metadata=* ]]; then
            a="metadata=wa2md-module-${CARGO_PKG_NAME}-${CARGO_PKG_VERSION:-0}"
        elif [[ "$a" == -Cmetadata=* ]]; then
            a="-Cmetadata=wa2md-module-${CARGO_PKG_NAME}-${CARGO_PKG_VERSION:-0}"
        fi
    fi
    args+=("$a")
    prev="$a"
done
exec "$rustc" "${args[@]}"
