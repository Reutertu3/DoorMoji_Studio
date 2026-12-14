#!/usr/bin/env bash
# Builds the browser version of DoorMoji Studio. The display serves it at /studio/ from its flash partition "studio".
#
#   ./web.sh                  -> target/web/
#   ./web.sh DIR              -> DIR (for example studio-web/ of the DoorMoji firmware: `idf.py flash` writes it)
#
# Needs: the Rust target wasm32-unknown-unknown (Arch Linux: rust-wasm; rustup: rustup target add ...) and
# wasm-bindgen-cli in the version of wasm-bindgen in Cargo.lock (cargo install wasm-bindgen-cli --version X --locked).
# wasm-opt (binaryen) makes the file smaller, when it is installed.
set -euo pipefail
cd "$(dirname "$0")"
OUT=${1:-target/web}

cargo build --lib --profile web --target wasm32-unknown-unknown --features web
mkdir -p "$OUT"
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir "$OUT" --out-name doormoji_studio \
    target/wasm32-unknown-unknown/web/doormojistudio.wasm
if command -v wasm-opt >/dev/null; then
    wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int -o "$OUT/doormoji_studio_bg.wasm" \
        "$OUT/doormoji_studio_bg.wasm"
fi
cp web/index.html "$OUT/"
ls -l "$OUT"
