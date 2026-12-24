#!/bin/bash
# metal test and step times of e2beb5cab (the turn lists written again), alone on the GPU
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src20/field-marshal; echo "Apple M1 Max, $(date)"; uptime
echo "== e2beb5cab, metal test, today's networks"
GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; code=$?; echo "test exit $code"
if [ $code -ne 0 ]; then echo "FAILED: the rest was not run"; exit 1; fi
echo "== e2beb5cab, steps columns-21"; target/release/examples/steps $N columns-21; echo "exit $?"
date; uptime
