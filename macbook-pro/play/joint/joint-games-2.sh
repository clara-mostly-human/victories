#!/bin/sh
# joint-games.sh REPO MAP FIRST PAIRS [WAY] [MS]: whole games on a Mac's GPU, the core and the waves in one search (`joint.rs`) against today's
# search, with the same time a move. 6 pairs (12 games) at 150 ms take about half an hour. Nothing else on the GPU.
# REPO: a checkout of claude/project-thread-xg7ap1 at the commit named with this request, built with `cargo build --release -p
# victris-gpusearch --examples`. NETS: folder of the networks the scouts play with. WAY: j16384 (z30: the halves tell each other 30 times a
# move and not 60). TODAY: today's search. Add nothing else: the same starts as the games of the waves alone, so that the two compare.
# From commit 9fa57a347: WAY j16384t8e4 (up to eight of the core's lines go down as one, the Neural Engine runs the network for the core's half)
# with PLAY_MODELS=folder of the Neural Engine's models (`mini-check-4.sh REPO build` makes it, ane-of-nets), or j16384t8 without them.
# Writes to joint-games.txt in the folder it is started from: a line a game, and one with every move that had few lines (FEW).
set -u
REPO=$(cd "$1" && pwd)/field-marshal; MAP=$2; FIRST=$3; PAIRS=$4; WAY=${5:-j16384}; MS=${6:-150}
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}; TODAY=${TODAY:-2k0t8h128w2048n512}
{ echo; (cd "$REPO" && git log -1 --format='%h %s'); date; echo "$WAY v $TODAY on $MAP, $MS ms"; } >> joint-games.txt
PLAY_SAY=0.2 PLAY_ROOM=${ROOM:-2000000,1200000} "$REPO/${CARGO_TARGET_DIR:-target}/release/examples/play" "$MAP" "$NETS/$MAP.json" "$PAIRS" "$FIRST" "$MS" "$WAY" "$TODAY" 2>&1 | tee -a joint-games.txt
