#!/bin/bash
# mem.sh: a line a minute on the training's memory; under 15% free first my frost solvers go, under 10% or with 1.5 GB more swapped out the training stops too. Ends when the training ends
S=/Users/me/Projects/victris/scratch; cd $S/gsp1/gsp
free() { memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'; }
swap() { sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'; }
w=$(swap); n=0; low=100; off=0
while [ -s run/main ] && kill -0 $(cat run/main) 2>/dev/null; do
  f=$(free); q=$(swap); [ $f -lt $low ] && low=$f
  if [ $f -lt 15 ] && [ $off = 0 ] && pgrep -f 'work2.sh' > /dev/null; then off=1; echo "$(date +%T) only $f% free: my solvers go"; (cd $S/seven/queue && ./yield.sh); fi
  if [ $f -lt 10 ] || [ $q -gt $((w+1500)) ]; then echo "$(date +%T) $f% free, $q MB swapped out: the training stops"; ./run.sh stop; break; fi
  [ $((n%12)) = 0 ] && { echo "$(date +%T) $f% free (least $low%), $q MB swapped out; $(ps -axo %cpu,comm | awk '/ownplay/ {o+=$1; next} /grow3/ {g+=$1; next} /node|python/ {b+=$1; next} {a+=$1} END {printf "cores: training %.1f, solvers %.1f, node and python %.1f, all else %.1f",o/100,g/100,b/100,a/100}'); $(grep '^forest' run/game.log 2>/dev/null | tail -1 | sed 's/, [0-9]* waves.*chip busy/, chip busy/' | cut -c1-230)"; low=100; }
  n=$((n+1)); sleep 5
done; echo "$(date +%T) the training is over, and so is my watch"
