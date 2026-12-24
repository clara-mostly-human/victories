#!/bin/sh
# look.sh REPO PART [MAP]: whole games followed tick by tick on a Mac's GPU, several searches side by side. Each keeps its own tree from move to move, as in a
# match, and every eighth position is judged by two deep searches of the two kinds, which begin anew (crates/gpusearch/examples/play.rs, PLAY_JUDGES).
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of the commit named with this request (claude/project-thread-xg7ap1), not the live bots' folder.
# PART: build   the program (no GPU, any time)
#       look    MAP columns-21 or pillars-21: 60 judged positions, about 7 minutes. Nothing else on the GPU, and the fast cores free. Under 8 GB of memory
# NETS: folder of the networks the scouts play with. WAYS: the searches; the last two are the judges.
# Writes look-MAP.txt in the folder it is started from: a line for each judged position (LOOK), and one for each search at the end (KEPT):
#   off      the part of its lines at other turns than the judges'
#   gives    what the judges think its turn gives up against their own
#   value    how far off its opinion of the position is
#   uneven   how much better its best turn is than its lines on average: near 0 for a search that goes where it is best
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; MAP=${3:-columns-21}
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}
B=2k0t8h128w2048n512; J=j16384t8
# today's search; the new rule; the rule of 2603c1aaa. (One more way of the two halves takes about 2.2 GB more; ${J}E60 is the new rule three times as strong)
WAYS=${WAYS:-$B $J ${J}K30E0}; JUDGES=${JUDGES:-$B w16384s2c2g2v10}
case $PART in
build) cd "$REPO" && nice cargo build --release -p victris-gpusearch --example play --example grade ;;
look)  { echo; (cd "$REPO" && git log -1 --format='%h %s'); date; uptime; } >> "look-$MAP.txt"
       PLAY_LOOK=${MANY:-60}:${LONG:-1500} PLAY_JUDGES=2 PLAY_ROOM=${ROOM:-2000000,1200000} "$REPO/${CARGO_TARGET_DIR:-target}/release/examples/play" "$MAP" "$NETS/$MAP.json" 0 0 150 $WAYS $JUDGES 2>&1 | tee -a "look-$MAP.txt" | grep KEPT ;;
*) echo "no part $PART"; exit 1 ;;
esac
