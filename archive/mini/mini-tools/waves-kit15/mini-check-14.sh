#!/bin/sh
# mini-check-14.sh REPO PART: how long it takes to move the store of the whole-chip search together on a real GPU, and what its core waits for.
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of the commit named in the thread (claude/project-thread-xg7ap1), not the live bots' folder.
# PART: build   the program (no GPU, any time)
#       check   8 moves of 450 ms a map with 300 ms of waiting after each, as in a game, and both trees gone through after each move: about a minute. Other work
#               on the GPU does not matter, live bots beside it are welcome. It must say "0 wrong"; "over time by ... at most" and "the waves' store was moved
#               together ... ms at most" are what we look for
#       lines   eight ways, 6 moves a map each, about 100 seconds in all, four of them with the Neural Engine: the less else on the GPU the better
# NETS: folder with arena-21.json, columns-21.json and pillars-21.json, 512x256: shock-trooper's. MODELS: their Neural Engine models for 663 inputs
# (MAP.whole.v512.mlmodelc): the folder ane-663 that mini-check-13.sh made.
# Writes mini-check-14.txt and mini-notes-14.txt (about 6 MB) in the folder it is started from. Both are wanted.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
: "${NETS:?the folder of shock-trooper networks}"
OUT=$HOME_/mini-check-14.txt; NOTES=$HOME_/mini-notes-14.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; export JOINT_MODELS=${MODELS:-$HOME_/ane-663}
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --example joint >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; } ;;
check) echo "== check" >> "$OUT"
       JOINT_EACH=1 JOINT_CHECK=1 JOINT_SET=batches=2,together=8 "$BIN/joint" "$NETS" 450 300 8 16384 >> "$OUT" 2>&1; bad=$?
       echo "exit $bad" >> "$OUT"; grep "moves of\|wrong\|exit" "$OUT" | tail -5 | sed 's/the core.s half.*over time/... over time/' | cut -c1-420; exit $bad ;;
lines) : > "$NOTES"
       for way in "0 batches=2,together=8" "0 batches=3,together=8,waiting=4096" "0 batches=2,together=8,share=0.015" "0 batches=2,together=8,sink=0.06" \
                  "2 batches=3,together=8,out=1" "2 batches=3,together=8,out=1,waiting=4096" \
                  "3 batches=3,together=8,out=2" "3 batches=3,together=8,out=1"; do
         set -- $way; echo "== Neural Engine $1, $2" | tee -a "$OUT" >> "$NOTES"
         JOINT_NOTES=$NOTES JOINT_NEW=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" 450 0 6 16384 >> "$OUT" 2>&1
       done; uptime >> "$OUT"; grep "new lines a move" "$OUT" | tail -24 | cut -c1-120; ls -l "$NOTES" ;;
*) echo "no part $PART"; exit 1 ;;
esac
