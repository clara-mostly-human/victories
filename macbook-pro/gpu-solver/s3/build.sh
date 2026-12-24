#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/gpu-solver/s3/gpu-solver-src-3/field-marshal
taskpolicy -b nice -n 19 cargo build --release -p marshal --features gpu --target-dir target-gpu --bin grow3 -j 2; echo "exit $?"
