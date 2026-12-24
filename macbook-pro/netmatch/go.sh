#!/bin/bash
# the match of the two columns networks, 150 ms a move; ends by itself when less than 20% of the memory is free
S=/Users/me/Projects/victris/scratch; cd $S/netmatch
./netmatch-2 columns-21 own:$PWD/g80 live:$PWD/live $PWD/g80-live.txt 1 ${1:-40} 150 >> run.out 2>> run.err &
P=$!; echo $P > pid
while kill -0 $P 2>/dev/null; do
  F=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
  [ "${F:-100}" -lt 20 ] && { echo "$(date) only $F% free: ended" >> run.err; kill $P; }
  sleep 10
done
