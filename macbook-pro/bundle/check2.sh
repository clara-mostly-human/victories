#!/bin/bash
# check.sh: the chip check of 0d6995e31 alone on the GPU, with a memory watch (6.5 GB, 15% free, or a macOS warning of 1.5 s end it). The training must be stopped before
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/src-0d69/field-marshal; say() { echo "$(date +%T) $*"; }
echo 0 > $S/seven/queue/most; (cd $S/seven/queue; ./yield-some.sh 9)
{ time bash tools/check-mac.sh $S/bundle/nets $S/bundle/models; } > $S/bundle/check-mac-0d6995e31-m1max.txt 2>&1 & t=$!; k=0; most=0
while kill -0 $t 2>/dev/null; do sleep .5; [ $(sysctl -n kern.memorystatus_vm_pressure_level) -gt 1 ] && k=$((k+1)) || k=0; q=$(pgrep -f 'release/build/victris-(gpusearch|forest)/[0-9a-f]*/out/' | head -1); [ -n "$q" ] || q=$(pgrep -f 'target/release/deps/\(metal\|memory\|pause\|shots\|undone\|victris_gpusearch\)-' | head -1); [ -n "$q" ] || continue
  m=$(top -l 1 -pid $q -stats mem 2>/dev/null | tail -1 | awk '{v=$1; f=1; if (v ~ /G/) f=1024; if (v ~ /K/) f=1/1024; printf "%d",(v+0)*f}'); f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); [ ${m:-0} -gt $most ] && most=$m
  [ $k -ge 3 ] || [ ${m:-0} -gt 6500 ] || [ $f -lt 15 ] && { say "MEMORY ($m MB, $f% free, $k looks at level 2): this test ends"; kill $q; k=0; sleep 1; }; done
wait $t; say "check over, exit $?, at most $most MB"; echo 1 > $S/seven/queue/most
