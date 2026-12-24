#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
q="taskpolicy -b nice -n 19 cargo"
cd $S/live/src12/field-marshal && $q build --release -p victris-gpusearch --example speed -j 2 && $q test --release -p victris-gpusearch --test metal --no-run -j 2 &&
cd $S/live/src13/field-marshal && $q build --release -p marshal --bin arena -j 2 && $q test --release -p victris-gpusearch --test metal --no-run -j 2
echo "exit $?"
