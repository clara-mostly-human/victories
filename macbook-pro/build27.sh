#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
q="taskpolicy -b nice -n 19 cargo"
cd $S/live/src27/field-marshal && $q build --release -p victris-gpusearch --example speed && GPUSEARCH_APART=1 $q build --release -p victris-gpusearch --example speed --target-dir target/apart
echo "exit $?"
