#!/bin/bash
set -e; cd "$(dirname "$0")/src/netbench"; RUSTFLAGS="-C target-cpu=native" cargo build --release; cp target/release/netbench ../../known; echo built
