#!/bin/bash
# go.sh: after the 30 games of bc8f2f163: today's search with 600 ms a move (A) against itself with 150 ms (B), the same starts, in pieces with both maps in turn:
# columns 6000-6007 and pillars 6200-6206 (30 games). Four frost solvers go on beside it: the two sides think one after the other, so both get the same Mac
S=/Users/me/Projects/victris/scratch; J=$S/play/four1; cd $J; . $S/env.sh; T=2k0t8h128w2048n512
say() { echo "$(date +%T) $*" >> $J/go.log; }
run() { # OUT CMD...: ended under 16% free memory, or by the file `stop`
    local o=$1; shift; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 16 ] || [ -e $J/stop ]; then say "ended $o with $f% free"; kill $p; fi
        sleep 2
    done
}
one() { [ -e stop ] && return; run $1-$2.out env PLAY_SAY=0.2 PLAY_ROOM=2000000,2000000 $S/src-bc8f/field-marshal/target/release/examples/play $1 $S/live/nets/$1.json $3 $2 150 $T@600 $T; say "$1 $2: $(grep -c '^GAME' $1-$2.out) games, $(grep -c 'no answer' $1-$2.out) silent"; }
while ! grep -q done $S/play/joint7/go.log 2>/dev/null; do sleep 2; done
say begin; one columns-21 6000 4; one pillars-21 6200 4; one columns-21 6004 4; one pillars-21 6204 3; say done
