#!/bin/bash
# go.sh: build ec26bda0c as it is; p16384t8 (two whole trees that tell each other what they know) against today's 2k1w2048n512, 150 ms a move each, every turn written, columns 7000-7004.
# Ends when the first 6 games are all lost. `stop` ends it now. The training program is stopped before and started again after it (../../gsp1/gsp/run.sh).
S=/Users/me/Projects/victris/scratch; J=$S/play/twin1; cd $J; . $S/env.sh; export PLAY_TURNS=1 PLAY_SAY=0.2 PLAY_ROOM=2000000,1200000
say() { echo "$(date +%T) $*" >> $J/go.log; }
lost6() { local g; g=$(cat C-*.out 2>/dev/null | grep '^GAME' | head -6); [ $(echo "$g" | grep -c GAME) = 6 ] && [ $(echo "$g" | awk '$3 == 0' | wc -l) = 6 ]; }
run() { local o=$1; shift; "$@" > $o 2>&1 & local p=$! f
    while kill -0 $p 2>/dev/null; do
        f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
        if [ "${f:-100}" -lt 16 ] || [ -e stop ] || grep -q '"for_A":NaN' $o || lost6; then say "ended $o with $f% free"; kill $p; fi
        sleep 2
    done; }
say begin; k=7000; end=7005; t=0; m=columns-21
while [ $k -lt $end ] && [ $t -lt 6 ] && [ ! -e stop ] && ! lost6; do
    run C-$m-$k.out $S/src-ec26/field-marshal/target/release/examples/play $m $S/live/nets-c220-p140/$m.json $((end-k)) $k 150 p16384t8 2k1w2048n512
    cp C-$m-$k.out last-$m-$k.txt; n=$(python3 -I keep.py C-$m-$k.out $k); lost6 && break
    [ $n -lt $end ] && { t=$((t+1)); say "pair $n is to be played again: $(grep -h 'panicked' -A1 last-$m-$k.txt | tail -1 | cut -c1-140)"; }
    [ ! -s C-$m-$k.out ] && rm C-$m-$k.out; k=$n
done
lost6 && say "the first 6 games are all lost: stopped"
say done
