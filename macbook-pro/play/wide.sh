#!/bin/bash
# 1cb059d6f: after 12 games of limit.sh, the tree of the wide waves held against the game, then wide waves against today's search by the clock
cd /Users/me/Projects/victris/scratch/play
while [ $(grep -c GAME limit.txt) -lt 12 ]; do sleep 1; done
for p in $(pgrep -f '^/bin/bash ./limit.sh'); do kill $p; done; pkill -x play-19; sleep 2
for m in columns pillars; do ../waves/bin/audit-20 $m-21 ../live/nets/$m-21.json 1 60 150ms w16384k2 400; done > audit-wide.txt 2>&1
go() { # OUT MAP START A B
    [ "$(grep -c "^$4 $2 GAME \($((2 * $3))\|$((2 * $3 + 1))\) " $1 2>/dev/null)" -ge 2 ] && return
    while [ -e hold ] && [ ! -e stop ]; do sleep 5; done
    [ -e stop ] && exit
    free=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%.*/\1/p'); [ "${free:-100}" -lt 20 ] && { echo "ended: $free% of the memory free" >> $1.log; exit; }
    r=$(PLAY_MOVES=1 ./play-20 $2 ../live/nets/$2.json 1 $3 150 $4 $5 2>> $1.log | sed -l "s/^/$4 $2 /" | tee -a $1.all | grep ' GAME ') && [ "$(echo "$r" | wc -l)" -eq 2 ] && echo "$r" >> $1
}
for k in 1 2 3 4 5 6; do for m in columns-21 pillars-21; do go wide.txt $m $k w16384k2 2t8h128w2048n512; done; done
