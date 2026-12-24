#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
q="taskpolicy -b nice -n 10 cargo"
cd $S/live/src22/field-marshal && $q build --release -p victris-gpusearch --example steps && $q test --release -p victris-gpusearch --test metal --no-run && cd $S/live/src21/field-marshal && $q build --release -p victris-gpusearch --example steps
echo "exit $?"
