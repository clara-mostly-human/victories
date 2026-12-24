#!/bin/bash
# build.sh: needs Rust (cargo) and, once, the network for one small package (serde_json)
set -e; cd "$(dirname "$0")/src/matchcpu"; RUSTFLAGS="-C target-cpu=native" cargo build --release; cp target/release/matchcpu ../../; echo built
