#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src31/field-marshal && taskpolicy -b nice -n 19 cargo build --release -p victris-gpusearch --example matchgpu && cp target/release/examples/matchgpu $S/match/matchnew; echo "exit $?"
