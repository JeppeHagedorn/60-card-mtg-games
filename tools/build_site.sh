#!/bin/sh
# Builds the engine for the web page into docs/. Needs: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")/.."
RUSTFLAGS="-C link-arg=-zstack-size=4194304 -C strip=symbols" cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/duelsim.wasm docs/engine.wasm
ls -l docs/engine.wasm
python3 tools/stamp.py
