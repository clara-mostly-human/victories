#!/bin/sh
# mini-check-8.sh REPO PART: the core's half with the Neural Engine, where the core reads the values straight from the Neural Engine's memory and the
# lists of turns come with the next batch (ff3b2d5a0 or later on claude/project-thread-xg7ap1), and one wave of the GPU's out at a time.
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of that commit, not the live bots' folder.
# PART: build   the programs and one test (no GPU, any time)
#       same    the GPU and the Neural Engine work positions out as the processor does (about 20 seconds)
#       holds   10 moves a map, after each one the whole tree is checked, and 300 ways of it against the engine and the network (20 seconds)
#       lines   six ways, 11 seconds each and a start: nothing else on the GPU
# NETS: folder of the networks spy-master plays with, MODELS: of their Neural Engine models (MAP.whole.v512.mlmodelc, by mini-check-4.sh).
# Writes mini-check-8.txt in the folder it is started from.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}; TICKS=${TICKS:-8}
OUT=$HOME_/mini-check-8.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; export JOINT_MODELS=${MODELS:-$HOME_/ane-of-nets}
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --examples >> "$OUT" 2>&1 && nice cargo test --release -p victris-gpusearch --test metal --no-run >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; } ;;
same)  GPUSEARCH_NETS=$NETS GPUSEARCH_MODELS=$JOINT_MODELS cargo test --release -p victris-gpusearch --test metal -- --nocapture 2>&1 | grep -v Compiling | tee -a "$OUT" ;;
holds) JOINT_CHECK=1 JOINT_BESIDE=2 JOINT_SET=${SET:-batches=3,together=8,out=1} "$BIN/joint" "$NETS" 150 50 10 16384 2>&1 | tee -a "$OUT" ;;
lines) for way in "0 batches=2,together=8" "0 batches=2,together=8,out=1" "2 batches=2,together=8,out=1" "2 batches=3,together=8,out=1" "2 batches=3,together=8,out=2" "2 batches=3,together=8,out=1,waiting=3072"; do
         set -- $way; echo "== Neural Engine $1, $2" >> "$OUT"
         JOINT_NEW=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" ${MS:-450} 0 "$TICKS" 16384 >> "$OUT" 2>&1
       done; uptime >> "$OUT"; grep -c "new lines" "$OUT" ;;
*) echo "no part $PART"; exit 1 ;;
esac
