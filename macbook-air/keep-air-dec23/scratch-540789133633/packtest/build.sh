#!/bin/sh
# builds the tools once (needs cargo and crates.io for serde_json)
cd "$(dirname "$0")/engine" && RUSTFLAGS="-C target-cpu=native" cargo build --release --examples 2>&1 | tail -3 && mkdir -p ../out && ls -la target/release/examples/kept target/release/examples/duel
