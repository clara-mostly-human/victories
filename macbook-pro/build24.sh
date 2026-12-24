#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src24/field-marshal && taskpolicy -b nice -n 19 cargo build --release -p victris-gpusearch --example steps && taskpolicy -b nice -n 19 cargo test --release -p victris-gpusearch --test metal --no-run
echo "exit $?"
