#!/bin/bash
# the next live release's timing (ae97c3a9d), alone on the GPU: metal test, step times, speed; then a 1024x512 columns network against 512x256
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
c="ae97c3a9d"; cd $S/live/src19/field-marshal
echo "Apple M1 Max, $(date)"; uptime
echo "== $c, metal test, today's networks"
GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; code=$?; echo "test exit $code"
if [ $code -ne 0 ]; then echo "FAILED: the rest was not run"; exit 1; fi
echo "== $c, steps columns-21"; target/release/examples/steps $N columns-21; echo "exit $?"
echo "== $c, speed 450 100 1200000 25 3,3n512,2w2048,2w2048n512"; target/release/examples/speed $N 450 100 1200000 25 3,3n512,2w2048,2w2048n512; echo "exit $?"
echo "== $c, GPUSEARCH_SIDE=1 speed 450 100 1200000 25 3w2048,4w2048"; GPUSEARCH_SIDE=1 target/release/examples/speed $N 450 100 1200000 25 3w2048,4w2048; echo "exit $?"
echo "== $c, metal test with the 1024x512 columns network (arena and pillars: today's 512x256)"
GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$S/live/nets13-1024 cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; echo "test exit $?"
for n in 1024 512; do
  echo "== $c, speed 450 100 1200000 25 3,3n512,2w2048n512, columns network of nets-13 with ${n} in its first layer (arena and pillars: today's)"
  target/release/examples/speed $S/live/nets13-$n 450 100 1200000 25 3,3n512,2w2048n512; echo "exit $?"
done
date; uptime
