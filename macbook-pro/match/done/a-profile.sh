#!/bin/bash
# what the core that keeps the tree spends its time on (the author's core-profile.sh), then what a wider network costs on arena when
# the game reaches the fight (25 moves); both 86bffad8d, nothing else running
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q '^exit' $S/build27.log; do sleep 1; done
mkdir -p $S/live/core-profile-m1max
$S/live/core-profile.sh $S/live/src27/field-marshal $S/live/nets $S/live/core-profile-m1max > $S/live/core-profile-m1max/printed.txt 2>&1; echo "exit $?" >> $S/live/core-profile-m1max/printed.txt
cd $S/live/src27/field-marshal
{ echo "86bffad8d, Apple M1 Max, $(date)"; uptime
  echo "== speed 450 100 1200000 25 2k0w2048n512, 512x256"; target/release/examples/speed $S/live/nets 450 100 1200000 25 2k0w2048n512; echo "exit $?"
  echo "== the same, GPUSEARCH_SIZE=1024x512"; GPUSEARCH_SIZE=1024x512 target/release/examples/speed $S/live/nets 450 100 1200000 25 2k0w2048n512; echo "exit $?"
  uptime; } > $S/live/wide25-86bffad8d-m1max.txt 2>&1
