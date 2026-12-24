#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q 'SPEED ENDED' $S/match/match.out; do sleep 1; done
cd $S/live/src16/field-marshal && cargo build --release -p victris-gpusearch --example steps
echo "exit $?"
