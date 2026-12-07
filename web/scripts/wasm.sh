#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
cargo build --release -p gram-web --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/src/wasm target/wasm32-unknown-unknown/release/gram_web.wasm
