#!/bin/bash
# lines a move of a 1024x512 columns network against a 512x256 one (nets-13.zip), alone on the GPU, on b1572af23
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src18/field-marshal; date
echo "== b1572af23, metal test with the 1024x512 network"
GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$S/live/nets13-1024 cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; echo "test exit $?"
for n in 512 1024; do
  echo "== b1572af23, speed, store of 1200000, folder nets13-$n"; target/release/examples/speed $S/live/nets13-$n 450 100 1200000 25 3,3n512,2w2048n512; echo "exit $?"
done
touch $S/live/nets13-done; date; uptime
