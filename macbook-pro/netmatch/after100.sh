#!/bin/bash
# after generation 100's match and the builds: how deep the lines of the three columns networks are on the same positions, then the GPU search's own tests
# with the new inputs (nothing else on the GPU; the fast cores' solver is frozen for the first part)
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/load
while pgrep -x netmatch-2 > /dev/null || ! grep -q '^exit' build-speed.log; do sleep 2; done
F=$(cat $S/seven/shotless/fast/pid); kill -STOP $F
for g in $S/live/nets nets-g100; do for n in $S/live/nets nets-g80 nets-g100; do
  echo "$(date +%T) positions of $(basename $g), network $(basename $n)"; SPEED_GAME=$g ./speed-deep $n 150 0 1200000 24 2t8h128w2048n512 2>&1 | grep '^columns' | cut -c1-420
done; done
kill -CONT $F
while ! grep -q '^exit' $S/netmatch/build-tests.log; do sleep 2; done
cd /Users/me/Projects/victris/repo/field-marshal/crates/gpusearch
for t in kernels metal flow; do echo "$(date +%T) test $t"; T=$(ls -t $S/src-ages-target/release/deps/$t-* | grep -v '\.d$' | head -1); $T --test-threads=1 2>&1 | tail -25 | cut -c1-300; done
echo "$(date +%T) end"
