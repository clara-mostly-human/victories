#!/bin/bash
# go.sh: after the 30 games with 600 ms: b6e827cc1, today's search with the mend of fault 30 (W250, A) against today's (B), 150 ms each, with the scouts' present networks
# (columns 220, pillars 140): 40 games, columns 5000-5009 and pillars 5100-5109, in pieces with both maps in turn. Frost solvers go on beside it: the two sides think one after the other
S=/Users/me/Projects/victris/scratch; J=$S/play/weigh1; cd $J; . $S/env.sh; export NETS=$S/live/nets-c220-p140 ROOM=2000000,800000 TODAY=2k1w2048n512
say() { echo "$(date +%T) $*" >> $J/go.log; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }   # a program of ours with what it started
run() { # OUT CMD...: ended under 16% free memory, or by the file `stop`
    local o=$1; shift; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 16 ] || [ -e $J/stop ]; then say "ended $o with $f% free"; all $p; fi
        sleep 2
    done
}
one() { [ -e stop ] && return; run $1-$2.out sh joint-games.sh $S/src-b6e8 $1 $2 $3 2k1w2048n512W250 150; say "$1 $2: $(grep -c '^GAME' $1-$2.out) games, $(grep -c 'no answer' $1-$2.out) silent"; }
export PLAY_TURNS=1   # (from the 11th game on the program writes every turn)
score() { cat *-5*.out | awk '/^GAME '"$1"'/ {n++; p+=$3} END {print (p > n/2) ? 1 : 0}'; }
one pillars-21 5100 5
if [ $(score 102) = 1 ]; then one columns-21 5005 5; one pillars-21 5105 5; else say "behind on pillars too: four more columns games for their turns, then the end"; one columns-21 5005 2; fi
say done
