#!/bin/bash
# 53bc67b3d: hand-overs written down ahead of time and several lines that go down the tree as one: tests, the core alone, whole searches
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q '^exit' $S/build29.log; do sleep 1; done
cd $S/live/src29/field-marshal
{ echo "53bc67b3d, Apple M1 Max, $(date)"; uptime
  for t in pause metal shots memory; do echo "== test $t"; GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test $t -- --nocapture --test-threads=1; echo "test exit $?"; done; uptime; } > $S/live/tests-53bc67b3d-m1max.txt 2>&1
{ echo "53bc67b3d, core alone, Apple M1 Max, $(date)"; uptime
  for again in 1 2; do for w in "1" "4 512" "8 512" "16 1024"; do echo "== core 700 6 $w"; target/release/examples/core $N 700 6 $w; echo "(exit $?)"; done; done; uptime; } > $S/live/core-53bc67b3d-m1max.txt 2>&1
{ echo "53bc67b3d, whole searches, Apple M1 Max, $(date)"; uptime
  for a in 0 12; do echo "== GPUSEARCH_AHEAD=$a speed 450 100 1200000 25"; GPUSEARCH_AHEAD=$a target/release/examples/speed $N 450 100 1200000 25 2k0w2048n512,2k0w2048n512t4h512,2k0w2048n512t8h512,2k0w2048n512t16h1024; echo "(exit $?)"; done; uptime; } > $S/live/speed-53bc67b3d-m1max.txt 2>&1
