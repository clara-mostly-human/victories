#!/bin/bash
# go.sh WAY: 30 games of the joint search of bc8f2f163 against today's at 150 ms, both seats: columns 6000-6007, pillars 6200-6206
S=/Users/me/Projects/victris/scratch; J=$S/play/joint7; cd $J; . $S/env.sh; export NETS=$S/live/nets
say() { echo "$(date +%T) $*" >> $J/go.log; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }   # a program of ours with what it started
run() { # OUT CMD...: ended under 20% free memory, or by the file `stop`
    local o=$1; shift; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 20 ] || [ -e $J/stop ]; then say "ended $1 with $f% free"; all $p; fi
        sleep 2
    done
}
echo "bc8f2f163, M1 Max" >> joint-games.txt; say "begin $1"
one() { [ -e stop ] && return; run $1-$2.out sh joint-games.sh $S/src-bc8f $1 $2 $3 $W; say "$1 $2: $(grep -c '^GAME' $1-$2.out) games"; }
W=$1; one columns-21 6000 8; one pillars-21 6200 7; say done
