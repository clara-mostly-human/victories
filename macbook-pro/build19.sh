#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src19/field-marshal && cargo build --release -p victris-gpusearch --example speed --example steps && cargo test --release -p victris-gpusearch --test metal --no-run
echo "exit $?"
