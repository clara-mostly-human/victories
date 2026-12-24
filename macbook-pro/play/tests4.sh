#!/bin/bash
# after tests3b.sh: narrower waves against today's search at equal time; both seats of a start, starts and maps in turns
cd /Users/me/Projects/victris/scratch/play
while pgrep -f tests3 > /dev/null; do sleep 2; done
for k in 1 2 3; do for w in w1024k2 w2048k2; do for m in columns-21 pillars-21; do
    while [ -e hold ]; do sleep 5; done
    [ -e stop ] && exit
    free=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%.*/\1/p'); [ "${free:-100}" -lt 20 ] && { echo "ended: $free% of the memory free" >> widths.txt; exit; }
    PLAY_SAY=0.3 ./play-13 $m ../live/nets/$m.json 1 $k 150 $w 2t8h128w2048n512 2>> widths.log | grep --line-buffered '^GAME' | sed "s/^/$w $m /" >> widths.txt
done; done; done
