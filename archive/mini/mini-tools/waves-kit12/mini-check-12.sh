#!/bin/sh
# mini-check-12.sh REPO PART: whether both trees of the whole-chip search still fit together on a real GPU, and where the time goes with the Neural Engine.
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of the commit named in the thread (claude/project-thread-xg7ap1), not the live bots' folder.
# PART: build   the program (no GPU, any time)
#       check   8 moves of 450 ms a map without and with the Neural Engine, with thinking between the moves, and both trees gone through after each: about a
#               minute. Other work on the GPU does not matter here. It must say "0 wrong" twice
#       lines   four ways without the Neural Engine, 6 moves a map each, about 70 seconds in all: nothing else on the GPU. The first is the new one, the second
#               stops as often as before, the third and fourth have 4,096 of the core's lines waiting and not 2,048 (the fourth in three batches at a time)
# NETS: folder of the networks spy-master plays with, MODELS: of their Neural Engine models (MAP.whole.v512.mlmodelc).
# Writes mini-check-12.txt and mini-notes-12.txt (about 1 MB) in the folder it is started from. Both are wanted.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}
OUT=$HOME_/mini-check-12.txt; NOTES=$HOME_/mini-notes-12.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; export JOINT_MODELS=${MODELS:-$HOME_/ane-of-nets}
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --example joint >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; } ;;
check) for way in "0 batches=2,together=8" "2 batches=3,together=8,out=1"; do
         set -- $way; echo "== check, Neural Engine $1, $2" >> "$OUT"
         JOINT_CHECK=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" 450 100 8 16384 >> "$OUT" 2>&1
         echo "exit $?" >> "$OUT"
       done; grep "wrong\|exit" "$OUT" | tail -8 ;;
lines) : > "$NOTES"
       for way in "0 batches=2,together=8" "0 batches=2,together=8,patient=2" "0 batches=2,together=8,waiting=4096" "0 batches=3,together=8,waiting=4096"; do
         set -- $way; echo "== Neural Engine $1, $2" | tee -a "$OUT" >> "$NOTES"
         JOINT_NOTES=$NOTES JOINT_NEW=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" 450 0 6 16384 >> "$OUT" 2>&1
       done; uptime >> "$OUT"; grep "new lines a move" "$OUT" | tail -12 | cut -c1-120; ls -l "$NOTES" ;;
*) echo "no part $PART"; exit 1 ;;
esac
