#!/bin/bash
# Builds web/h92.wasm. Needs: rustup target add wasm32-unknown-unknown
set -eu
cd "$(dirname "$0")"
cargo build --release -p h92web --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/h92web.wasm web/h92.wasm
