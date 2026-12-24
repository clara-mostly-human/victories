#!/bin/bash
# evening.sh: the hour's count of the training, its stop (the games under way are kept), then gsp11's check and sweep in its own folder (9 minutes, ends at a warning of macOS), then trees.sh's grade (18 minutes) with a memory guard, then pick.sh until 19:45. The training is started again by hand, or by itself 5 minutes after the end
S=/Users/me/Projects/victris/scratch; . $S/env.sh; G=$S/gsp1/gsp; say() { echo "$(date +%T) $*"; }
while [ $(date +%H%M%S) -lt 172212 ]; do sleep 2; done
say "count: $(grep '^forest' $G/run/game.log | tail -1)"; (cd $G; ./run.sh stop | tail -2); say "training stopped, $(memory_pressure -Q | sed -n 's/.*percentage: //p') free"
cd $S/gsp11; ( ./m1max.sh check > check11.print 2>&1; echo "== $(date +%T) sweep" > sweep11.print; ./m1max.sh sweep >> sweep11.print 2>&1; echo "exit $?" >> sweep11.print ) & t=$!; w=0; k=0; : > mem11.log
while kill -0 $t 2>/dev/null; do sleep 1; k=$((k+1)); l=$(sysctl -n kern.memorystatus_vm_pressure_level); [ $l -gt 1 ] && w=$((w+1)) || w=0
  [ $((k%10)) -eq 0 ] && p=$(pgrep -f "^$S/gsp11/field-marshal/target/release" | head -1) && [ -n "$p" ] && echo "$(date +%T) $(top -l 1 -pid $p -stats mem | tail -1), $(memory_pressure -Q | sed -n 's/.*percentage: //p') free" >> mem11.log
  if [ $w -ge 2 ]; then say "macOS warns: the measuring ends"; c=$(pgrep -P $t); kill $t $c; pkill -f "^$S/gsp11/field-marshal/target/release"; break; fi; done
say "gsp11 measured"; cat sweep11.print | cut -c1-900; echo 1 > $S/seven/queue/most
B=$S/src-c1f1/field-marshal/target/release/examples/compare; cd $S/trees
NAME=m1max MINUTES=18 sh kit/trees.sh $S/src-c1f1 grade > grade.log 2>&1 & t=$!; w=0; k=0
while kill -0 $t 2>/dev/null; do
  sleep 5; k=$((k+1)); p=$(pgrep -f "^$B look"); [ -n "$p" ] || continue; m=$(top -l 1 -pid $(echo $p | cut -d' ' -f1) -stats pid,mem 2>/dev/null | awk '/^[0-9]/ {v=$2; f=1; if (v ~ /G/) f=1024; printf "%d",(v+0)*f}'); f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); l=$(sysctl -n kern.memorystatus_vm_pressure_level)
  [ $l -gt 1 ] && w=$((w+1)) || w=0; [ $((k%12)) -eq 0 ] && say "grade: $m MB, $f% free, level $l; $(tail -1 grade.log)"
  if [ "${m:-0}" -gt 6000 ] || [ $f -lt 15 ] || [ $w -ge 2 ]; then say "TOO MUCH MEMORY ($m MB, $f% free, level $l): the grade ends"; kill $t; pkill -f "^$B look"; break; fi
done
say "grade over"; tail -3 grade.log; tail -2 trees-grade-m1max.err
$S/cmp/pick.sh
for i in $(seq 60); do sleep 5; kill -0 $(cat $G/run/main 2>/dev/null) 2>/dev/null && exit; [ -e $S/cmp/newpack ] && { say "the training waits for its new package"; exit; }; done
cd $G; ./run.sh; (nohup ../mem.sh >> ../mem.log 2>&1 &); say "training on again by itself"
