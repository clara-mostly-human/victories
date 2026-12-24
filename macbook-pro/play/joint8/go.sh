#!/bin/bash
# go.sh: build 2bf7fa91f, the joint search (A) against today's (B), both with the mend of the rounded sums (fault 31), 150 ms each, networks columns 220 and pillars 140,
# every turn written: columns 7000-7007 and pillars 7100-7106 (30 games), in pieces with both maps in turn. After 20 games it stops if one side has 2 points of them or fewer.
# Five frost solvers go on beside it: the two sides think one after the other
S=/Users/me/Projects/victris/scratch; J=$S/play/joint8; cd $J; . $S/env.sh; export PLAY_TURNS=1 PLAY_SAY=0.2 PLAY_ROOM=2000000,1200000
say() { echo "$(date +%T) $*" >> $J/go.log; }
run() { # OUT CMD...: ended under 16% free memory, or by the file `stop`
    local o=$1; shift; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 16 ] || [ -e $J/stop ] || grep -q '"for_A":NaN' $o; then say "ended $o with $f% free"; kill $p; fi
        sleep 2
    done
}
# MAP FIRST PAIRS: until all pairs are played; a pair in which the program broke (or counted with NaN) is played again, at most six times in all
one() {
    local k=$2 end=$(($2+$3)) t=0 n
    while [ $k -lt $end ] && [ $t -lt 6 ] && [ ! -e stop ]; do
        run $1-$k.out $S/src-2bf7/field-marshal/target/release/examples/play $1 $S/live/nets-c220-p140/$1.json $((end-k)) $k 150 j16384t8 2k1w2048n512
        cp $1-$k.out last-$1.out; n=$(python3 -I keep.py $1-$k.out $k); [ $n -lt $end ] && { t=$((t+1)); say "broke in pair $n of $1: $(grep -h 'panicked' -A1 last-$1.out | tail -1 | cut -c1-120)"; }
        [ $n = $k ] && [ ! -s $1-$k.out ] && rm $1-$k.out; k=$n
    done; say "$1 $2: played up to pair $((k-1))"
}
one pillars-21 7100 5; one columns-21 7000 5
if [ $(cat *-7*.out | awk '/^GAME/ {n++; p+=$3} END {print (p<=2 || p>=n-2) ? 1 : 0}') = 1 ]; then say "one side is far behind after 20: the end"; else one columns-21 7005 3; one pillars-21 7105 2; fi
say done
