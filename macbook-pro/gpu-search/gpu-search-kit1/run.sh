#!/bin/sh
# Builds once, then checks the end of a line on this Mac's GPU against the Rust engine on three maps, with the time of each part.
# About 1 minute after the build. Everything goes to out/ too.
cd "$(dirname "$0")"; mkdir -p out
(cd metal && cargo build --release --examples 2>&1 | grep -v "^ *Compiling" | tail -5) || exit 1
B=metal/target/release/examples
for m in arena-21 columns-21 pillars-21; do $B/leafcheck $m $m.json 32768 2>&1 | tee out/leafcheck-$m.txt; done
