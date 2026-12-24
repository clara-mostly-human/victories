#!/bin/bash
# after pillars 110 against 90: grade.sh of 1f229114b on columns and pillars, alone on the GPU, the setups match's fast part frozen, its slow part going on
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade5; . $S/env.sh; export NETS=$S/live/nets
say() { echo "$(date +%T) $*" >> go.log; }
fast() { for p in $(pgrep -x arena); do [ "$(ps -o pri= -p $p | tr -d ' ')" -gt 4 ] && kill $1 $p; done; }   # (the slow part has priority 4)
while pgrep -x netmatch-3 > /dev/null; do sleep 1; done; say "110 against 90 over: $(grep -c '^GAME' $S/netmatch/p110-p90.txt) games"
( while [ ! -e over ]; do fast -STOP; sleep 5; done ) & W=$!   # (each 16 games are a new process)
rm -f over; sleep 2
for a in "columns-21 5000" "pillars-21 5100"; do m=${a% *}; echo "1f229114b, M1 Max" >> grade-$m.txt
  sh grade.sh $S/src-1f22 grade $a > $m.out 2>&1 & P=$!
  while kill -0 $P 2>/dev/null; do
    f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
    if [ "${f:-100}" -lt 14 ] || [ -e stop ]; then say "ended $m with $f% free"; pkill -P $P; kill $P; fi
    sleep 3
  done
  say "$m $(grep -c POSITION grade-$m.txt) positions"
done
touch over; wait $W; fast -CONT; say done
