#!/bin/bash
# the side-by-side check of 5c6980400 alone on the Mac, after a full build
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src4/field-marshal && cargo build --release -p victris-gpusearch -p marshal --examples --bins > $S/live/build4.log 2>&1; echo "build exit $?"
cd $S/live && sh ./side-by-side-check2.sh $S/live/src4 $S/live/nets
cp side-by-side-output.txt side-by-side-5c6980400-m1max.txt
echo "== $(date +%T) check ended"
