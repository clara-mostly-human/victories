#!/bin/bash
# go.sh WAY: 60 games of the joint search of 2603c1aaa against today's at 150 ms, both seats: columns 6000-6007, pillars 6200-6206, columns 6100-6107, pillars 6300-6306
S=/Users/me/Projects/victris/scratch; J=$S/play/joint6; cd $J; . $S/env.sh; export NETS=$S/live/nets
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
echo "2603c1aaa, M1 Max" >> joint-games.txt; say "begin $1"
one() { [ -e stop ] && return; run $1-$2.out sh joint-games.sh $S/src-2603 $1 $2 $3 $W; say "$1 $2: $(grep -c '^GAME' $1-$2.out) games"; }
W=$1; one columns-21 6000 8; one pillars-21 6200 7; one columns-21 6100 8; one pillars-21 6300 7; say done
