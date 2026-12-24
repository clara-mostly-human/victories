#!/bin/bash
# metal test of 5bac0b5f4 (game step and inputs in one step), then the step times of 1d637de4e and of 5bac0b5f4, alone on the GPU
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src22/field-marshal; echo "Apple M1 Max, $(date)"; uptime
echo "== 5bac0b5f4, metal test, today's networks"
GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; code=$?; echo "test exit $code"
echo "== 1d637de4e, steps columns-21"; $S/live/src21/field-marshal/target/release/examples/steps $N columns-21; echo "exit $?"
if [ $code -ne 0 ]; then echo "FAILED: 5bac0b5f4 was not timed"; exit 1; fi
echo "== 5bac0b5f4, steps columns-21"; target/release/examples/steps $N columns-21; echo "exit $?"
date; uptime
