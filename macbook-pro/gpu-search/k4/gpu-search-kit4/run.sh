#!/bin/sh
# Builds once, then runs the steady flow on this Mac: checks its trees against the C++ steps, times a round trip to the GPU,
# and counts lines a move. About 50 seconds a map after the build. Everything goes to out/ too.
#   ./run.sh              all three maps
#   ./run.sh arena-21     one map
cd "$(dirname "$0")"; mkdir -p out
(cd metal && cargo build --release --examples 2>&1 | grep -v "^ *Compiling" | tail -5) || exit 1
B=metal/target/release/examples
$B/leafcheck arena-21 arena-21.json 32768 2>&1 | tee out/leafcheck.txt
for m in ${1:-arena-21 columns-21 pillars-21}; do $B/flowrun $m $m.json 4 0.45 2>&1 | tee out/flowrun-$m.txt; for w in 1 6; do echo "$w at once"; $B/walkcost $m $m.json 40000 $w; done 2>&1 | tee out/walkcost-$m.txt; done
