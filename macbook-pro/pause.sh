#!/bin/bash
# pause.sh | pause.sh on: freezes, or lets go on, every match, grade and solver of ours on this Mac (for when Mike needs it)
W=-STOP; [ "$1" = on ] && W=-CONT
for n in arena play grade netmatch-3 grow3; do for p in $(pgrep -x $n); do ps -o command= -p $p | grep -q '/Projects/victris/\|^./netmatch\|^./grow3' && kill $W $p && echo "$W $n $p"; done; done
for p in $(pgrep -f 'victris/scratch/seven/queue/(spreadq2|reduceq3).py'); do kill $W $p && echo "$W job $p"; done
