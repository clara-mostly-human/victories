#!/bin/bash
# f7717c3da, the new v12 candidate: a batch counts only when the GPU has written all its lists. Its tests, then the speed against 37b05c1af by turns
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/xf7717c3da/field-marshal
{ echo "f7717c3da, Apple M1 Max, $(date)"; uptime
  for t in undone metal memory; do echo "== test $t"; GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test $t -- --nocapture --test-threads=1; echo "test exit $?"; done; uptime; } > $S/live/tests-f7717c3da-m1max.txt 2>&1
for c in 37b05c1af f7717c3da; do cd $S/live/x$c/field-marshal; cargo build --release -p victris-gpusearch --example speed > $S/live/build-$c.log 2>&1; echo "exit $?" >> $S/live/build-$c.log; done
{ echo "37b05c1af against f7717c3da, whole searches, Apple M1 Max, $(date)"; uptime
  for round in 1 2; do for c in 37b05c1af f7717c3da; do echo "== round $round, $c: speed 450 100 1200000 25, hand-overs one by one"
    GPUSEARCH_AHEAD=0 $S/live/x$c/field-marshal/target/release/examples/speed $N 450 100 1200000 25 2k0w2048n512t8h128; echo "(exit $?)"; done; done; uptime; } > $S/live/speed-f7717c3da-m1max.txt 2>&1
