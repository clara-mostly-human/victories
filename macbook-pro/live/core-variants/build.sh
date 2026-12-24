#!/bin/bash
# the builds of run.sh, ahead of time on the two slow cores, in a folder of 86bffad8d inside scratch instead of a git worktree in the system's temp folder
S=/Users/me/Projects/victris/scratch; D=$S/live/core-variants
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src27v/field-marshal || exit 1
cp $D/core.rs crates/gpusearch/examples/core.rs
for v in 0 1 2 3 4; do
  cp $D/flow_v$v.h crates/gpusearch/src/flow.h
  taskpolicy -b nice -n 19 cargo build --release -p victris-gpusearch --example core || { echo "BUILD FAILED v$v"; exit 1; }
  cp target/release/examples/core $D/core$v; echo "built v$v $(date +%T)"
done
echo "ALL BUILT"
