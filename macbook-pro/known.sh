#!/bin/bash
# the next live release's timing (b1572af23), alone on the GPU: metal test, step times on it and on 41538223f, speed with two store sizes
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
echo "Apple M1 Max, $(date)"; uptime
echo "== b1572af23, metal test"; cd $S/live/src18/field-marshal
GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; code=$?; echo "test exit $code"
if [ $code -ne 0 ]; then echo "FAILED: the rest was not run"; exit 1; fi
echo "== b1572af23, steps columns-21"; target/release/examples/steps $N columns-21; echo "exit $?"
echo "== 41538223f, steps columns-21"; $S/live/src10/field-marshal/target/release/examples/steps $N columns-21; echo "exit $?"
for room in 500000 1200000; do
  echo "== b1572af23, speed, store of $room"; target/release/examples/speed $N 450 100 $room 25 3,3n512,2w2048,2w2048n512; echo "exit $?"
done
if [ -d $S/live/nets13-1024 ] && [ -d $S/live/nets13-512 ]; then $S/known13.sh; fi
date; uptime
