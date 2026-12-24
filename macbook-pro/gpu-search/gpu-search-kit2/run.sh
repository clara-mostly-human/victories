#!/bin/sh
# Builds once, then runs the whole search on this Mac's GPU: first against the same steps as C++, then lines a move at 256 to
# 2,048 lines a wave. About 1 minute a map after the build. Everything goes to out/ too.
#   ./run.sh              all three maps
#   ./run.sh arena-21     one map
cd "$(dirname "$0")"; mkdir -p out
(cd metal && cargo build --release --examples 2>&1 | grep -v "^ *Compiling" | tail -5) || exit 1
for m in ${1:-arena-21 columns-21 pillars-21}; do metal/target/release/examples/gpusearch $m $m.json 4 0.45 2>&1 | tee out/gpusearch-$m.txt; done
