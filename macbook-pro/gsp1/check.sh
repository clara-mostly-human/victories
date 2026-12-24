#!/bin/bash
# check.sh: `m1max.sh check` once the games of joint8 are over and the build is there; ended under 20% free memory, or when more than 1 GB more is swapped out
S=/Users/me/Projects/victris/scratch; cd $S/gsp1/gsp; . $S/env.sh
until grep -q ' done' $S/play/joint8/go.log && ! pgrep -f 'm1max.sh build' > /dev/null; do sleep 3; done
swap() { sysctl -n vm.swapusage | sed 's/.*used = \([0-9]*\).*/\1/'; }
[ -x field-marshal/target/release/ownplay ] || { echo "no program: not run"; exit 1; }
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }
w=$(swap); low=100; echo "$(date +%T) check begins, $(memory_pressure -Q | tail -1), $w MB swapped out"
./m1max.sh check > check.print 2>&1 & p=$!
while kill -0 $p 2>/dev/null; do
  f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p'); [ $f -lt $low ] && low=$f
  [ $f -lt 20 ] || [ $(swap) -gt $((w+1024)) ] && { echo "$(date +%T) ENDED for the memory: $f% free, $(swap) MB swapped out"; all $p; }
  sleep 1
done
echo "$(date +%T) check over; least free memory $low%, $(swap) MB swapped out"
