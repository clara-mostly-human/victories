#!/bin/bash
# batches kept in order by a fence (a trial, cf50bd5bc): the metal test with it, then the step times without and with it, alone on the GPU
S=/Users/me/Projects/victris/scratch; N=$S/live/nets
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q '^exit' $S/build24.log; do sleep 1; done
cd $S/live/src24/field-marshal
{ echo "cf50bd5bc, Apple M1 Max, $(date)"; uptime
  echo "== GPUSEARCH_FENCE=1, metal test, today's networks"
  GPUSEARCH_FENCE=1 GPUSEARCH_ALONE=1 GPUSEARCH_NETS=$N cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1; echo "test exit $?"
  echo "== steps columns-21, without"; target/release/examples/steps $N columns-21; echo "exit $?"
  echo "== steps columns-21, GPUSEARCH_FENCE=1"; GPUSEARCH_FENCE=1 target/release/examples/steps $N columns-21; echo "exit $?"
  uptime; } > $S/live/fence-cf50bd5bc-m1max.txt 2>&1
