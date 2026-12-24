#!/bin/sh
# mini-check-13.sh REPO PART: the whole-chip search with the networks of 663 inputs (what the scouts play), on a real GPU and with the Neural Engine.
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of the commit named in the thread (claude/project-thread-xg7ap1), not the live bots' folder.
# PART: build   the programs (no GPU, any time)
#       check   first Neural Engine models for 663 inputs are made from the ones for 643 (MODELS, into the folder ane-663 here), then 8 moves of 450 ms a map
#               without and with the Neural Engine, with thinking between the moves, and both trees gone through after each: about a minute and a half. Other
#               work on the GPU does not matter. It must say "0 wrong" twice, and "the Neural Engine read ..." in the second half
#       tests   the kernels against the processor, with these networks: about a minute, "test result: ok" twice
# NETS: folder with arena-21.json, columns-21.json and pillars-21.json, 512x256, of which one at least has 663 inputs ("in":663 at the beginning or the end of the
# file): shock-trooper's. MODELS: folder with the Neural Engine models of any 512x256 networks for 643 inputs (MAP.whole.v512.mlmodelc), as in the checks before.
# Writes mini-check-13.txt in the folder it is started from.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
: "${NETS:?the folder of shock-trooper networks}"
OUT=$HOME_/mini-check-13.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; MODELS=${MODELS:-$HOME_/ane-of-nets}
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; for m in arena-21 columns-21 pillars-21; do echo "$m: $(grep -o '"in": *[0-9]*' "$NETS/$m.json")"; done; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --example joint >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; }
       nice cargo test --release -p victris-gpusearch --test metal --test ocean --no-run >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; } ;;
check) if [ ! -d "$HOME_/ane-663" ]; then mkdir "$HOME_/ane-663" && python3 -I crates/gpusearch/tools/nine_models.py "$NETS" "$MODELS" "$HOME_/ane-663" >> "$OUT" 2>&1 || { tail -3 "$OUT"; exit 1; }; fi
       export JOINT_MODELS=$HOME_/ane-663
       for way in "0 batches=2,together=8" "2 batches=3,together=8,out=1"; do
         set -- $way; echo "== check, Neural Engine $1, $2" >> "$OUT"
         JOINT_CHECK=1 JOINT_BESIDE=$1 JOINT_SET=$2 "$BIN/joint" "$NETS" 450 100 8 16384 >> "$OUT" 2>&1
         is=$?; echo "exit $is" >> "$OUT"; [ $is = 0 ] && tail -3 "$OUT" | grep -q "^0 wrong" || bad=1
       done; grep "wrong\|exit\|Neural\|neural" "$OUT" | tail -14 | cut -c1-200; exit ${bad:-0} ;;
tests) GPUSEARCH_NETS=$NETS nice cargo test --release -p victris-gpusearch --test metal --test ocean -- --nocapture >> "$OUT" 2>&1; bad=$?; echo "exit $bad" >> "$OUT"; grep "test result\|panicked\|how long ago\|they part\|of 12 parted" "$OUT" | tail -24 | cut -c1-200; exit $bad ;;
*) echo "no part $PART"; exit 1 ;;
esac
