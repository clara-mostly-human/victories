#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q 'SPEED ENDED' $S/match/match.out; do sleep 1; done
cd $S/selfplay/src4/play && RUSTFLAGS="-C target-cpu=native" nice -n 19 cargo build --release && cp target/release/batchplay $S/selfplay/run/batchplay4
echo "exit $?"
