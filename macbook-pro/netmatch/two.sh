#!/bin/bash
# two games at once of the two columns networks, 150 ms a move: starts A..B in one, C..D in the other; both end when less than 18% of the memory is free
S=/Users/me/Projects/victris/scratch; cd $S/netmatch; : > pids
go() { ./netmatch-2 columns-21 own:$PWD/g80 live:$PWD/live $PWD/g80-live.txt $1 $2 150 >> run.out 2>> run$3.err & echo $! >> pids; }
go 19 6 a; go 25 6 b
while pgrep -x netmatch-2 > /dev/null; do
  F=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
  [ "${F:-100}" -lt 18 ] && { echo "$(date) only $F% free: ended" >> run.err; kill $(cat pids); }
  sleep 5
  # (the games after the 60th, while nothing else waits)
  if ! kill -0 $(sed -n 1p pids) 2>/dev/null && [ ! -e more ] && [ ! -e stop ]; then touch more; go 31 5 a; fi
  if [ -e more ] && [ ! -e more2 ] && ! kill -0 $(sed -n 2p pids) 2>/dev/null && [ ! -e stop ]; then touch more2; go 36 5 b; fi
done
