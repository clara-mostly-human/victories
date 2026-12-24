#!/bin/sh
# grade.sh REPO PART [MAP] [FIRST] [POSITIONS]: how good the turns are that searches choose, each at its true speed on this Mac's GPU, held against two
# deep searches of the two kinds (crates/gpusearch/examples/grade.rs).
# Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of the commit named in the thread (claude/project-thread-xg7ap1), not the live bots' folder.
# PART: build   the program (no GPU, any time)
#       grade   MAP columns-21 or pillars-21: 120 positions from some 25 games, about 12 minutes. Nothing else on the GPU, and the fast cores free
# NETS: folder of the networks the scouts play with. WAYS: the searches, the first is what the others are held against.
# Writes grade-MAP.txt in the folder it is started from.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; MAP=${3:-columns-21}; FIRST=${4:-2000}; MANY=${5:-120}
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}
B=2k0t8h128w2048n512; J=j16384t8
# today's search; both halves; no large steps early in the move; rests where a wave brings few lines; the steps as they were (faults 3 and 4 not mended);
# all of these for 150 ms, then the first two and the waves alone for as many lines
WAYS=${WAYS:-$B@150 $J@150 ${J}v10@150 ${J}u20p1@150 ${J}s10c10g10v10x0@150 $B@300000l $J@300000l w16384@300000l}
case $PART in
build) cd "$REPO" && nice cargo build --release -p victris-gpusearch --example grade ;;
grade) { echo; (cd "$REPO" && git log -1 --format='%h %s'); date; uptime; } >> "grade-$MAP.txt"
       GRADE_LONG=${LONG:-1500} "$REPO/${CARGO_TARGET_DIR:-target}/release/examples/grade" "$NETS" "$MAP" "$FIRST" "$MANY" 150 $WAYS 2>&1 | tee -a "grade-$MAP.txt" | grep -v POSITION ;;
*) echo "no part $PART"; exit 1 ;;
esac
