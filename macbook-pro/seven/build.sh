#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/seven/src-0919/field-marshal && cargo build --release -p marshal --bin grow3 > $S/seven/build.log 2>&1; echo "exit $?" >> $S/seven/build.log
