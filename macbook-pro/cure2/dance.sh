#!/bin/bash
# dance.sh: once the builds are over and gsp13 has its ten-minute number: training stopped, the chip check of 0d6995e31, then the whole games (package 2) with a memory watch until they end
S=/Users/me/Projects/victris/scratch; . $S/env.sh; say() { echo "$(date +%T) $*"; }; A=$S/cure/cure-duel; B=$S/cure2/cure-duel
until grep -q 'prebuild over' $A/prebuild.out && grep -q 'tests built' $S/bundle/build0d69.out; do sleep 2; done; say "builds over"
until grep -q '^forest, 600 s' $S/gsp11/run/game.log; do sleep 2; done; sleep 2
grep '^forest' $S/gsp11/run/game.log | cut -c1-330 > $S/cure2/slice16.txt; (cd $S/gsp11; ./run.sh stop | tail -1); say "training stopped"
$S/bundle/check2.sh; say "chip check over"; echo 0 > $S/seven/queue/most
cd $B || exit 1; for w in old new; do mkdir -p $w/playbooks; cp $A/$w/marshal $w/marshal; sed "s|@NETS@|$B/nets|" playbook.json > $w/playbooks/default.json; done; cp $A/fleet fleet; mkdir -p run; touch run/patched; chmod +x games.sh
./games.sh start; sw=$(sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'); k=0; n=0; last=0; low=100
while [ -e run/loop.pid ] && kill -0 $(cat run/loop.pid) 2>/dev/null; do sleep 1; n=$((n+1)); [ $(sysctl -n kern.memorystatus_vm_pressure_level) -gt 1 ] && k=$((k+1)) || k=0
  f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); q=$(sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'); [ $f -lt $low ] && low=$f
  if [ $k -ge 5 ] || [ $f -lt 10 ] || [ $q -gt $((sw+1500)) ]; then say "MEMORY: $f% free, $((q-sw)) MB more swapped out, warned for $k s: the games stop"; ./games.sh stop; break; fi
  [ $((n%60)) = 0 ] && { g=$(python3 -I score.py | head -1); say "$(./games.sh status | head -1), $f% free (least $low%), $((q-sw)) MB more swapped out; $g"; low=100; d=$(( $(echo $g | cut -d' ' -f1) / 20 )); [ $d -gt $last ] && { last=$d; say "SCORE at $((d*20))"; python3 -I score.py; }; }; done
say "games over: $(tail -1 log.txt)"; python3 -I score.py; say "dance.sh over"
