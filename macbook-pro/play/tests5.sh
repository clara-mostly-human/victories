#!/bin/bash
# after tests4.sh: the full width on the starts it has not played yet, as in tests4.sh
cd /Users/me/Projects/victris/scratch/play
while pgrep -f tests4 > /dev/null; do sleep 2; done
for k in 2 3 4 5; do for w in w8192k2; do for m in columns-21 pillars-21; do
    while [ -e hold ]; do sleep 5; done
    [ -e stop ] && exit
    free=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%.*/\1/p'); [ "${free:-100}" -lt 20 ] && { echo "ended: $free% of the memory free" >> widths.txt; exit; }
    PLAY_SAY=0.3 ./play-13 $m ../live/nets/$m.json 1 $k 150 $w 2t8h128w2048n512 2>> widths.log | grep --line-buffered '^GAME' | sed "s/^/$w $m /" >> widths.txt
done; done; done
