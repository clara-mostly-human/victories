#!/bin/bash
set -e; cd "$(dirname "$0")/src"; RUSTFLAGS="-C target-cpu=native" cargo build --release -p victris-gpusearch --example steps --example speed; cp target/release/examples/steps target/release/examples/speed ../; echo built
