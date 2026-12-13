#!/usr/bin/env bash
# Build the ChipCAM plugin as a WebAssembly component and zip it as chipcam.zip.
# Needs Rust with the wasm32-unknown-unknown target, plus wasm-tools.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
stage=target/stage/chipcam
rm -rf target/stage && mkdir -p "$stage/icons"
wasm-tools component new target/wasm32-unknown-unknown/release/chipcam.wasm -o "$stage/chipcam.wasm"
wasm-tools validate "$stage/chipcam.wasm"
python3 -c "import json,sys; json.dump(json.load(open(sys.argv[1])), open(sys.argv[2], 'w'), separators=(',', ':'), ensure_ascii=False)" plugin.json "$stage/plugin.json"
cp icons/*.svg "$stage/icons/"
rm -f chipcam.zip
(cd "$stage" && zip -qXr ../../../chipcam.zip plugin.json chipcam.wasm icons)
ls -l chipcam.zip
