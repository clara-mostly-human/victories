#!/bin/sh
# The new search with the network of some batches on the Neural Engine, on the live machine, in parts of under a minute.
# Only while spy-master is held out of matches. No bot, no token.
#
#   sh neural-engine-check.sh REPO KIT PART
#
# REPO: a checkout of claude/project-thread-xg7ap1 at ba85fa44c or later. KIT: neural-engine-beside.zip unpacked (its nets and models).
# PART: build  the programs (no GPU; any time)
#       right  the Neural Engine's answers against the processor's
#       4      columns, last two layers there      5  columns, the whole network there      6  open map, last two layers there
#       two    two searches at once, each a process of its own, GPU alone and then with the Neural Engine: as two live bots
# A way "1/3/4/2048": of 3 batches in turn 1 goes to the Neural Engine, 4 are out at once, 2,048 lines wait at most. 0/1/3/1024 is
# v10's. All ways go through the same 6 positions of a game.
# Adds to neural-engine-check-output.txt in the folder it is started from.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; KIT=$(cd "$2" && pwd); PART=$3
OUT=$PWD/neural-engine-check-output.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; DIR=$(mktemp -d)
say() { echo "== $(date +%H:%M:%S) $*" | tee -a "$OUT"; }
run() { say "$*"; "$@" >> "$OUT" 2>&1; say "exit $?"; }
beside() { "$BIN/beside" "$KIT/nets" "$KIT/models" "$@"; }
{ echo; git -C "$REPO" log -1 --format='%h %s'; uptime; } >> "$OUT" 2>&1
cd "$REPO" || exit 1
case $PART in
build) run cargo build --release -p victris-gpusearch --examples
       run cargo test --release -p victris-gpusearch --test engine --no-run ;;
right) run env GPUSEARCH_NETS="$KIT/nets" GPUSEARCH_ENGINE="$KIT/models" cargo test --release -p victris-gpusearch --test engine -- --nocapture ;;
4)     run beside columns-21 tail 0/1/3/1024,0/1/2/2048,1/4/4/2048,1/3/4/2048,1/2/4/2048 6 2 ;;
5)     run beside columns-21 whole 0/1/3/1024,0/1/2/2048,1/4/4/2048,1/3/4/2048,1/2/4/2048 6 2 ;;
6)     run beside arena-21 tail 0/1/3/1024,0/1/2/2048,1/4/4/2048,1/3/4/2048,1/2/4/2048 6 2 ;;
two)   for w in 0/1/3/1024 1/3/4/2048 1/2/4/2048; do
           beside columns-21 tail $w 20 1 > "$DIR/other.txt" 2>&1 & run beside arena-21 tail $w 20 1
           wait; say "at the same time:"; cat "$DIR/other.txt" >> "$OUT"
       done ;;
*) echo "no part $PART"; exit 1 ;;
esac
say "done: $OUT"
