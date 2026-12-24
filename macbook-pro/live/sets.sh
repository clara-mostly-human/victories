#!/bin/bash
# sets 2 to 4 of the games on 5c6980400 with three batches out (AHEAD 3 in gpuflow.rs, my one change), after its tests
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/src4/field-marshal
cargo build --release -p victris-gpusearch -p marshal --examples --bins > $S/live/build4b.log 2>&1; echo "build exit $?"
cargo test --release -p victris-gpusearch --test flow --test kernels > $S/live/tests4.txt 2>&1; a=$?
cargo test --release -p marshal --test pvflow -- --nocapture >> $S/live/tests4.txt 2>&1; b=$?
echo "flow and kernels exit $a, pvflow exit $b"
[ $a = 0 ] && [ $b = 0 ] || { echo "== $(date +%T) sets ended: a test failed"; exit 1; }
for k in 2 3 4; do
  echo "== $(date +%T) games, seed $k"
  ARENA_THINK=1 target/release/arena --pairs 1 --seed $k --threads 1 --a $S/live/books/flow.json --b $S/live/books/live.json > $S/live/games-5c6980400-3out-seed$k.txt 2>&1
  echo "exit $?"
done
echo "== $(date +%T) sets ended"
