#!/bin/sh
# mini-check-7.sh REPO PART: one search on the whole chip (`joint.rs`), where the Neural Engine now runs the network for the core's half, so that the
# GPU's time goes to the waves. Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# For the mini and the M1 Max.
# REPO: a checkout of claude/project-thread-xg7ap1 at the commit named with this request, not the live bots' folder.
# PART: build   the programs and one test (no GPU, any time). The Neural Engine's models are those of `mini-check-4.sh REPO build`
#       same    the GPU and the Neural Engine work positions out as the processor does (about 2 minutes)
#       holds   10 moves a map, after each one the whole tree is checked, and 300 ways of it against the engine and the network (about a minute)
#       ways    the lines (about 3 minutes): nothing else on the GPU
#       one     the lines with one wave out at a time, so that the core's batches wait behind one and not two (about a minute, the programs of
#               `build` at 883a49d6c do): nothing else on the GPU. MS: ms a move, 450
# SET: settings for `holds`, such as together=8 (commits after 19cad79ad)
# NETS: folder of the networks spy-master plays with, MODELS: of their Neural Engine models. Writes mini-check-7.txt in the folder it is started from.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}; TICKS=${TICKS:-8}
OUT=$HOME_/mini-check-7.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; export JOINT_MODELS=${MODELS:-$HOME_/ane-of-nets}
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --examples >> "$OUT" 2>&1 && nice cargo test --release -p victris-gpusearch --test metal --no-run >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; } ;;
same)  GPUSEARCH_NETS=$NETS GPUSEARCH_MODELS=$JOINT_MODELS cargo test --release -p victris-gpusearch --test metal -- --nocapture 2>&1 | grep -v Compiling | tee -a "$OUT" ;;
holds) for b in ${BESIDE:-0 2}; do JOINT_CHECK=1 JOINT_BESIDE=$b JOINT_SET=${SET:-} "$BIN/joint" "$NETS" 150 50 10 16384 2>&1 | tee -a "$OUT"; done ;;
ways)  for way in "0 batches=2" "0 batches=2,together=8" "2 batches=2,together=8" "2 batches=3,together=8" "2 batches=4,together=8" "2 batches=4" "3 batches=4,together=8" "2 batches=4,together=8,slices=60"; do
         set -- $way; echo "== Neural Engine $1, $2" >> "$OUT"
         JOINT_NEW=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" 450 0 "$TICKS" 16384 >> "$OUT" 2>&1
       done; uptime >> "$OUT"; grep -c "new lines" "$OUT" ;;
one)   for way in "0 batches=2,together=8" "0 batches=2,together=8,out=1" "2 batches=3,together=8,out=1" "2 batches=4,together=8,out=1" "2 batches=4,together=8,out=1,waiting=4096"; do
         set -- $way; echo "== Neural Engine $1, $2" >> "$OUT"
         JOINT_NEW=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" ${MS:-450} 0 "$TICKS" 16384 >> "$OUT" 2>&1
       done; uptime >> "$OUT"; grep -c "new lines" "$OUT" ;;
*) echo "no part $PART"; exit 1 ;;
esac
