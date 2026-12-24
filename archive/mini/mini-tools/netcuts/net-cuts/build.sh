#!/bin/bash
set -e; cd "$(dirname "$0")/src"; RUSTFLAGS="-C target-cpu=native" cargo build --release -p victris-gpusearch --example steps; cp target/release/examples/steps ../; echo built
