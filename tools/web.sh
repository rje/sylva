#!/bin/sh
# Builds Sylva for the web page: tools/web.sh. Needs `rustup target add wasm32-unknown-unknown` once.
set -e
cd "$(dirname "$0")/.."
cargo build --release --manifest-path crates/sylva-web/Cargo.toml --target wasm32-unknown-unknown --target-dir target/web
ls -l target/web/wasm32-unknown-unknown/release/sylva_web.wasm
