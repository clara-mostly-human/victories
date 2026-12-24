#!/bin/bash
# go.sh: build 2bf7fa91f with the mend for lost moves of the store; 150 ms a move each, against today's 2k1w2048n512, every turn written, the starts of joint8's first 20 games
# (columns 7000-7004, pillars 7100-7104): set A (w16384, the GPU half alone), then the crash test (../../crash1/test.sh), then set B (j16384t8M0).
# `hold`: ends the game under way when it is over, and waits until the file is gone. `stop`: ends now. Three frost solvers go on beside it.
S=/Users/me/Projects/victris/scratch; J=$S/play/sets1; cd $J; . $S/env.sh; export PLAY_TURNS=1 PLAY_SAY=0.2 PLAY_ROOM=2000000,1200000
say() { echo "$(date +%T) $*" >> $J/go.log; }
run() { # OUT CMD...: ended under 16% free memory, by the file `stop`, or by `hold` when a game ends
    local o=$1; shift; "$@" > $o 2>&1 & local p=$! f n=
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        [ -e hold ] && [ -z "$n" ] && n=$(grep -c '^GAME' $o)
        if [ "${f:-100}" -lt 16 ] || [ -e stop ] || grep -q '"for_A":NaN' $o || { [ -n "$n" ] && [ $(grep -c '^GAME' $o) -gt $n ]; }; then say "ended $o with $f% free"; kill $p; fi
        sleep 2
    done
}
# SET SPEC MAP FIRST PAIRS: until all pairs are played; a pair that broke, or was ended, is played again
one() {
    local w=$1 a=$2 m=$3 k=$4 end=$(($4+$5)) t=0 n
    while [ $k -lt $end ] && [ $t -lt 6 ] && [ ! -e stop ]; do
        while [ -e hold ]; do sleep 2; done
        run $w-$m-$k.out $S/src-2bf7/field-marshal/target/release/examples/play $m $S/live/nets-c220-p140/$m.json $((end-k)) $k 150 $a 2k1w2048n512
        cp $w-$m-$k.out last-$w-$m.txt; n=$(python3 -I keep.py $w-$m-$k.out $k); [ $n -lt $end ] && { [ -e hold ] || t=$((t+1)); say "pair $n of $w $m is to be played again: $(grep -h 'panicked' -A1 last-$w-$m.txt | tail -1 | cut -c1-120)"; }
        [ ! -s $w-$m-$k.out ] && rm $w-$m-$k.out; k=$n
    done; say "$w $m $4: played up to pair $((k-1))"
}
until grep -q 'check over\|not run' $S/gsp1/check.watch; do sleep 2; done
say begin; one A w16384 columns-21 7000 5; one A w16384 pillars-21 7100 5; say "A done"
while [ -e hold ]; do sleep 2; done; $S/crash1/test.sh > $S/crash1/test.print 2>&1; say "crash test done"
one B j16384t8M0 columns-21 7000 5; one B j16384t8M0 pillars-21 7100 5; say "B done"
say done
