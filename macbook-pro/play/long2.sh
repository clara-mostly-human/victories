#!/bin/bash
# d3a1aaf61's search against today's by the clock (150 ms), two widths in turns (8,192 is out after two rounds: 1 of 8), both seats of a start
cd /Users/me/Projects/victris/scratch/play
while ! grep -q '^exit' ../waves/two-at-once.log 2>/dev/null || [ ! -e play-18 ]; do sleep 2; done
[ -e ../waves/stray-time.log ] || ../timed.sh ../waves/stray-time.log ../waves/stray-time.sh
o=mended.txt
for k in 1 2 3 4 5; do for m in columns-21 pillars-21; do for w in w2048k2 w4096k2; do
    [ "$(grep -c "^$w $m GAME \($((2 * k))\|$((2 * k + 1))\) " $o 2>/dev/null)" -ge 2 ] && continue
    while [ -e hold ] && [ ! -e stop ]; do sleep 5; done
    [ -e stop ] && exit
    free=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%.*/\1/p'); [ "${free:-100}" -lt 20 ] && { echo "ended: $free% of the memory free" >> $o.log; exit; }
    r=$(PLAY_SAY=0.3 ./play-18 $m ../live/nets/$m.json 1 $k 150 $w 2t8h128w2048n512 2>> $o.log | tee -a $o.all | grep '^GAME') && [ "$(echo "$r" | wc -l)" -eq 2 ] && echo "$r" | sed "s/^/$w $m /" >> $o
done; done; done
