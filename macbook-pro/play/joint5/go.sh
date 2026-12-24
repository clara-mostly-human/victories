#!/bin/bash
# go.sh WAY: 30 games of the joint search of 1f229114b against today's at 150 ms: columns 3000-3007, pillars 3100-3106, both seats
S=/Users/me/Projects/victris/scratch; J=$S/play/joint5; cd $J; . $S/env.sh; export NETS=$S/live/nets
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
echo "1f229114b, M1 Max" >> joint-games.txt; say "begin $1"
run columns-21.out sh joint-games.sh $S/src-1f22 columns-21 3000 8 $1; say "columns $(grep -c '^GAME' columns-21.out)"
[ -e stop ] || run pillars-21.out sh joint-games.sh $S/src-1f22 pillars-21 3100 7 $1; say "pillars $(grep -c '^GAME' pillars-21.out)"; say done
