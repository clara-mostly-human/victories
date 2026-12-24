#!/bin/bash
# after the games on the board: grade.sh of 2ca9ac9ca on columns and pillars, alone on the GPU, the solver of the fast cores frozen, the one of the slow cores going on
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade3; . $S/env.sh; export NETS=$S/live/nets
say() { echo "$(date +%T) $*" >> go.log; }
while pgrep -x netmatch-3 > /dev/null; do sleep 1; done; say "$(grep -c '^GAME' $S/netmatch/p100-p90.txt) games of pillars 100 against 90"
F=$(cat $S/seven/shotless/fast/pid); kill -STOP $F; sleep 2
for a in "columns-21 4000" "pillars-21 4100"; do m=${a% *}; echo "2ca9ac9ca, M1 Max" >> grade-$m.txt
  sh grade.sh $S/src-2ca9 grade $a > $m.out 2>&1 & P=$!
  while kill -0 $P 2>/dev/null; do
    f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
    if [ "${f:-100}" -lt 14 ] || [ -e stop ]; then say "ended $m with $f% free"; pkill -P $P; kill $P; fi
    sleep 3
  done
  say "$m $(grep -c POSITION grade-$m.txt) positions"
done
kill -CONT $F; say done
