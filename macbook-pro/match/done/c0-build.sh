#!/bin/bash
# batchplay with LIVE=1 for lessons too
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/selfplay/src4live/play && RUSTFLAGS="-C target-cpu=native" cargo build --release --bins --example cover > $S/selfplay/build-live.log 2>&1; echo "exit $?" >> $S/selfplay/build-live.log
cp target/release/batchplay target/release/examples/cover $S/selfplay/run5/

# and the game program with every searched move noted
cd $S/live/src37/field-marshal && cargo build --release -p marshal --bin arena > $S/live/build37.log 2>&1; echo "exit arena $?" >> $S/live/build37.log
