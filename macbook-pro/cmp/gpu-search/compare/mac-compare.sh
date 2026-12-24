#!/bin/sh
# mac-compare.sh REPO: the live GPU search and the Neural Engine's on the same positions, by counted lines (thread "Move the whole live search onto the GPU").
# Starts no bot, uses no token. REPO: a checkout of claude/project-thread-xg7ap1 at the commit named with the request. The GPU should be free: some 6 minutes, 4 GB.
# Writes mac-compare-columns-21.txt and mac-compare-pillars-21.txt in the folder it is started from; put them into gpu-search/compare/mac/ of the shared folder.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; HERE=$(cd "$(dirname "$0")" && pwd); HOME_=$PWD
cd "$REPO" && cargo build --release -p victris-gpusearch --example compare || exit 1
BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples/compare
export COMPARE_MODELS=${MODELS:-$HERE/../engine/ane-c220-p200} COMPARE_STEP=5
for m in columns-21 pillars-21; do
  "$BIN" look "$HERE/iso" $m "$HERE/games-$m.txt" 2 24 g330000 e330000 g600000 g600000n0 > "$HOME_/mac-compare-$m.txt" 2> "$HOME_/mac-compare-$m.err"
  echo "$m: exit $?, $(grep -c ^SAID "$HOME_/mac-compare-$m.txt") answers"; tail -2 "$HOME_/mac-compare-$m.err"
done
