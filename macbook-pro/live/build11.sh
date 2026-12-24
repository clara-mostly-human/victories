#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
while ! grep -q '^exit' $S/match/build.log; do sleep 1; done
cd $S/live/src11/field-marshal || exit 1
taskpolicy -b nice -n 19 cargo build --release -p victris-gpusearch --example speed -j 3 && taskpolicy -b nice -n 19 cargo test --release -p victris-gpusearch --test metal --no-run -j 3
echo "exit $?"
