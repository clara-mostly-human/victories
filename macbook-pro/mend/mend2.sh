#!/bin/bash
# mend.sh: mend-mac.sh's own runs (the same commands, networks, places, lines and files; its checkout is scratch/src-97ea with the two patches): first `time`, then `games` by AT at once until END or a file stop.
# Memory: over LIMIT MB together, under 15% free, or a warning of macOS at two looks 0.5 s apart ends the match that began last, and one fewer runs from then on (that match begins again at the end). score20/score40.
S=/Users/me/Projects/victris/scratch; C=$S/cmp/gpu-search/compare; BIN=$S/src-97ea2/field-marshal/target/release/examples/compare; L=200000; AT=${AT:-4}; LIMIT=8500; END=${END:-1950}
. $S/env.sh; cd $S/mend || exit 1; say() { echo "$(date +%T) $*"; }; rm -f stop; mkdir -p mend-nets && cp $C/iso/*.json mend-nets/ || exit 1
free() { memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'; }; level() { sysctl -n kern.memorystatus_vm_pressure_level; }
until grep -q 'Finished\|^error' two/build.out; do sleep 1; done; grep -q Finished two/build.out || { say "no build"; exit 1; }
O=$S/src-97ea/field-marshal/target/release/examples/compare; ls mend-*-90[0-9][0-9].txt > v1
# each old match ends when the game under way does; what it had left is played by the new build
for f in $(cat v1); do echo "$f $(grep -c ^GAME $f)"; done > v1.at
while p=$(pgrep -f "^$O play"); do for q in $p; do set -- $(ps -o command= -p $q); [ $# -lt 6 ] && continue; f=mend-$4-$5.txt; a=$(awk -v f=$f '$1==f {print $2}' v1.at); n=$(grep -c ^GAME $f); [ $n -gt ${a:-0} ] && { kill $q; say "$f ends with $n games"; }; done
  sleep 1; [ $(level) -gt 1 ] && { sleep 1; [ $(level) -gt 1 ] && kill $(echo $p | awk '{print $NF}'); }; [ $(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p') -lt 15 ] && kill $(echo $p | awk '{print $NF}'); done
if [ "${1:-}" != games ]; then
say "time begins, $(free)% free"; export COMPARE_MODELS=$S/cmp/gpu-search/engine/ane-c220-p200 COMPARE_STEP=9
for m in columns-21 pillars-21; do "$BIN" look mend-nets $m "$C/games-$m.txt" 2 12 g@450 g@450x1 e@450 e@450x1 > "mend2-time-$m.txt" 2> "mend2-time-$m.err" & t=$!; w=0
  while kill -0 $t 2>/dev/null; do sleep .5; [ $(level) -gt 1 ] && w=$((w+1)) || w=0; [ $w -ge 3 ] && { say "macOS warns: ends"; kill $t; }; done
  wait $t; echo "$m: exit $?, $(grep -c ^SAID "mend2-time-$m.txt") answers"; tail -2 "mend2-time-$m.err" | cut -c1-300; done; say "time is over"
fi
rm -f left; for m in columns-21 pillars-21; do for h in 9000 9010; do n=$(grep -c ^GAME mend-$m-$h.txt); [ $n -lt 10 ] && echo "$m $((h+n)) $((10-n))"; done; done > left
for first in 9020 9040; do for m in columns-21 pillars-21; do for half in 0 10; do echo "$m $((first + half)) 10"; done; done; done >> left; cat left | tr '\n' ';'; echo
begin() { read -r m f c < left || return; sed 1d left > left.new; mv left.new left; "$BIN" play mend-nets $m $f $c g${L}n128 g${L}n128x1 > mend-$m-$f.txt 2> mend-$m-$f.err & say "begins $m $f"; }
say "games begin, $AT at once"; k=0; w=0
while :; do
  n=$(pgrep -f "^$BIN play" | wc -l | tr -d ' '); [ $n -eq 0 ] && [ ! -s left ] && break
  if [ -e stop ] || [ $(date +%H%M) -ge $END ]; then say "stops"; pkill -f "^$BIN play"; break; fi
  [ $n -lt $AT ] && [ -s left ] && { begin; sleep 1; continue; }
  for z in 1 2 3 4 5 6; do [ $(level) -gt 1 ] && w=$((w+1)) || w=0; [ $w -ge 2 ] && break; sleep .5; done; k=$((k+1))
  p=$(pgrep -f "^$BIN play" | tr '\n' ' '); g=$(cat mend-*-90[0-9][0-9].txt | grep -c ^GAME); f=$(free)
  mb=$(top -l 1 $(for q in $p; do echo -pid $q; done) -stats pid,mem 2>/dev/null | awk '/^[0-9]/ {v=$2; x=1; if (v ~ /G/) x=1024; if (v ~ /K/) x=1/1024; s+=(v+0)*x} END {printf "%d",s}')
  for z in 20 40; do if [ $g -ge $z ] && [ ! -e score$z ]; then python3 -I score.py . > score$z.part; mv score$z.part score$z; say "at $g games: $(tail -1 score$z)"; fi; done
  [ $((k%20)) -eq 0 ] && say "$mb MB in $(echo $p | wc -w | tr -d ' ') matches, $f% free, level $(level), $g games over"
  if [ $w -ge 2 ] || [ ${mb:-0} -gt $LIMIT ] || [ $f -lt 15 ]; then q=$(pgrep -n -f "^$BIN play"); a=$(ps -o command= -p $q | awk '{print $4,$5,$6}'); say "MEMORY ($mb MB, $f% free): ends $a, one fewer at once"; kill $q; w=0; sleep 3; set -- $a; [ $(grep -c ^GAME mend-$1-$2.txt) -lt 3 ] && echo "$a" >> left; [ $AT -gt 1 ] && AT=$((AT-1)); fi
done
grep -h ^SCORE mend-*-90*.txt; python3 -I score.py . ; say "mend.sh over"
