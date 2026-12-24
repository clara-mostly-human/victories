#!/bin/bash
# e9e3c2814: hand-overs written down ahead of time and several lines that go down the tree as one: tests, the core alone, whole searches
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q '^exit' $S/build30.log; do sleep 1; done
cd $S/live/src30/field-marshal
{ echo "e9e3c2814, Apple M1 Max, $(date)"; uptime
  for t in pause metal shots memory; do echo "== test $t"; GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test $t -- --nocapture --test-threads=1; echo "test exit $?"; done; uptime; } > $S/live/tests-e9e3c2814-m1max.txt 2>&1
{ echo "e9e3c2814, core alone, Apple M1 Max, $(date)"; uptime
  for again in 1 2; do for w in "1" "4 128" "8 128" "16 64" "32 32"; do echo "== core 700 6 $w"; target/release/examples/core $N 700 6 $w; echo "(exit $?)"; done; done; uptime; } > $S/live/core-e9e3c2814-m1max.txt 2>&1
{ echo "e9e3c2814, whole searches, Apple M1 Max, $(date)"; uptime
  for a in 0 12; do echo "== GPUSEARCH_AHEAD=$a speed 450 100 1200000 25"; GPUSEARCH_AHEAD=$a target/release/examples/speed $N 450 100 1200000 25 2k0w2048n512,2k0w2048n512t4h128,2k0w2048n512t8h128,2k0w2048n512t16h64,2k0w2048n512t32h32; echo "(exit $?)"; done; uptime; } > $S/live/speed-e9e3c2814-m1max.txt 2>&1
