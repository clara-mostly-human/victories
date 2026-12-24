#!/bin/bash
# on the slow cores, beside the matches: the next release's timing programs (b1572af23), the step timer of 41538223f, the fifth GPU solver
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
q="taskpolicy -b nice -n 19 cargo"
cd $S/live/src18/field-marshal && $q build --release -p victris-gpusearch --example speed --example steps -j 2 && $q test --release -p victris-gpusearch --test metal --no-run -j 2 &&
cd $S/live/src10/field-marshal && $q build --release -p victris-gpusearch --example steps -j 2 &&
cd $S/gpu-solver/s5/gpu-solver-src-5/field-marshal && $q build --release -p marshal --features gpu --target-dir target-gpu --bin grow3 -j 2
echo "exit $?"
