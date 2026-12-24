#!/bin/bash
# after the judged pair: the same pair by the clock with a line for every move, by the version that played until now; then the match goes on, 2,048 first
cd /Users/me/Projects/victris/scratch/play
while pgrep -f judge4.sh > /dev/null; do sleep 1; done
PLAY_MOVES=1 ./play-13m columns-21 ../live/nets/columns-21.json 1 1 150 w8192k2 2t8h128w2048n512 > moves1.txt 2> moves1.log
../timed.sh ../waves/two-at-once.log ../waves/two-at-once.sh
W=2t8h128w2048n512; PLAY_APART=0.015 PLAY_JUDGE=1:400 ./play-16 columns-21 ../live/nets/columns-21.json 1 1 150 w8192k2 $W $W@400 $W@150 w8192k2@400 w8192k2@150 w2048k2@150 > apart1.txt 2> apart1.log
for x in "w4096k2 1" "w2048k2 2" "w4096k2 2" "w2048k2 3" "w4096k2 3" "w2048k2 4" "w4096k2 4" "w2048k2 5" "w4096k2 5"; do set -- $x; for m in columns-21 pillars-21; do
    while [ -e hold ]; do sleep 5; done
    [ -e stop ] && exit
    free=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%.*/\1/p'); [ "${free:-100}" -lt 20 ] && { echo "ended: $free% of the memory free" >> widths.txt; exit; }
    PLAY_SAY=0.3 ./play-13 $m ../live/nets/$m.json 1 $2 150 $1 2t8h128w2048n512 2>> widths.log | grep --line-buffered '^GAME' | sed "s/^/$1 $m /" >> widths.txt
done; done
