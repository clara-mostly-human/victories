#!/bin/bash
# pillars generation 90 against the live pillars network, 150 ms a move, two games at once: starts 1-13 in one, 14-25 in the other; begins after the grading.
# Both end when less than 18% of the memory is free, or after the games on the board when there is a file `stop`.
S=/Users/me/Projects/victris/scratch; cd $S/netmatch
while ! grep -q ' done$' $S/waves/grade2/go.log; do sleep 2; done
rm -f stop hold; : > pids
go() { ./netmatch-3 pillars-21 own:$PWD/p90 live:$PWD/plive $PWD/p90-live.txt $1 $2 150 >> run.out 2>> run$3.err & echo $! >> pids; }
go 1 13 a; go 14 12 b
while pgrep -x netmatch-3 > /dev/null; do
  F=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
  [ "${F:-100}" -lt 18 ] && { echo "$(date) only $F% free: ended" >> run.err; kill $(cat pids); }
  sleep 5
done
