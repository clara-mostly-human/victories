#!/bin/bash
# mend4.sh: the repaired baseline (scratch/src-97ea4), games only: from fresh starts, after gsp12's check and sweep, AT at once until END, in four/. The memory guard as in mend3.sh.
S=/Users/me/Projects/victris/scratch; C=$S/cmp/gpu-search/compare; BIN=$S/src-97ea4/field-marshal/target/release/examples/compare; L=200000; AT=${AT:-3}; LIMIT=8500; END=${END:-1950}
. $S/env.sh; cd $S/mend || exit 1; say() { echo "$(date +%T) $*"; }; rm -f stop
free() { memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'; }; level() { sysctl -n kern.memorystatus_vm_pressure_level; }
until grep -q 'core.sh over' $S/cmp/core.out; do sleep 1; done; until grep -q 'Finished\|^error' four/build.out; do sleep 1; done; grep -q Finished four/build.out || { say "no build"; exit 1; }
for first in 9000 9020 9040; do for m in columns-21 pillars-21; do for half in 0 10; do echo "$m $((first + half)) 10"; done; done; done > left
begin() { read -r m f c < left || return; sed 1d left > left.new; mv left.new left; "$BIN" play mend-nets $m $f $c g${L}n128 g${L}n128x1 > four/mend-$m-$f.txt 2> four/mend-$m-$f.err & say "begins $m $f"; }
say "games begin, $AT at once"; k=0; w=0
while :; do
  n=$(pgrep -f "^$BIN play" | wc -l | tr -d ' '); [ $n -eq 0 ] && [ ! -s left ] && break
  if [ -e stop ] || [ $(date +%H%M) -ge $END ]; then say "stops"; pkill -f "^$BIN play"; break; fi
  [ $n -lt $AT ] && [ -s left ] && { begin; sleep 1; continue; }
  for z in 1 2 3 4 5 6; do [ $(level) -gt 1 ] && w=$((w+1)) || w=0; [ $w -ge 2 ] && break; sleep .5; done; k=$((k+1))
  p=$(pgrep -f "^$BIN play" | tr '\n' ' '); g=$(cat four/mend-*-90[0-9][0-9].txt | grep -c ^GAME); f=$(free)
  mb=$(top -l 1 $(for q in $p; do echo -pid $q; done) -stats pid,mem 2>/dev/null | awk '/^[0-9]/ {v=$2; x=1; if (v ~ /G/) x=1024; if (v ~ /K/) x=1/1024; s+=(v+0)*x} END {printf "%d",s}')
  for z in 20 40; do if [ $g -ge $z ] && [ ! -e four/score$z ]; then python3 -I score.py four > four/score$z.part; mv four/score$z.part four/score$z; say "at $g games: $(tail -1 four/score$z)"; fi; done
  [ $((k%20)) -eq 0 ] && say "$mb MB in $(echo $p | wc -w | tr -d ' ') matches, $f% free, level $(level), $g games over"
  if [ $w -ge 2 ] || [ ${mb:-0} -gt $LIMIT ] || [ $f -lt 15 ]; then q=$(pgrep -n -f "^$BIN play"); a=$(ps -o command= -p $q | awk '{print $4,$5,$6}'); say "MEMORY ($mb MB, $f% free): ends $a, one fewer at once"; kill $q; w=0; sleep 3; set -- $a; h=$(grep -c ^GAME four/mend-$1-$2.txt); [ $h -lt $3 ] && [ $h -ge 0 ] && echo "$1 $(($2+h)) $(($3-h))" >> left; [ $AT -gt 1 ] && AT=$((AT-1)); fi
done
grep -h ^SCORE four/mend-*-90*.txt; python3 -I score.py four; say "mend4.sh over"
