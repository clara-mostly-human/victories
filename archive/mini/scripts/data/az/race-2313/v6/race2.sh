#!/bin/sh
# v6 race in the 23:13Z setup: NAME BIN THREADS [extra]; stops after 180 s or when all 547 positions of cpu.jsonl are done
V=/Volumes/Projects/victris/data/az/race-2313/v6; cd /Volumes/Projects/victris
name=$1; bin=$2; t=$3; shift 3
rm -f $V/$name.store*   # this run's own scratch store only
T0=$(date +%s); echo $T0 > $V/$name.t0
taskpolicy -b nice -n 15 $bin --list $V/../g24.txt --all-ticks 1 --maxdist 6 --vs songbirdx_com --max 3 --bound 1 --store-min 2 --budget 90 --entries ${ENT:-1500000} --one-bits 23 --threads $t --store $V/$name.store --out $V/$name.jsonl "$@" > $V/$name.err 2>&1 &
P=$!
while kill -0 $P 2>/dev/null; do
  sleep 5
  kill -0 $P 2>/dev/null || break
  N=$(python3 $V/have.py $V/keys.txt $V/$name.jsonl)
  echo "$(( $(date +%s) - T0 )) $N $(ps -o %cpu= -p $P) $(top -l 1 -pid $P -stats mem | tail -1) $(sysctl -n vm.loadavg | awk '{print $2}')" >> $V/$name.prog
  if [ -e /Volumes/Projects/victris/data/run/batch.pause ]; then echo "batch.pause" >> $V/$name.prog; break; fi
  [ $N -ge 547 ] && break
  [ $(( $(date +%s) - T0 )) -ge 180 ] && break
done
date +%s > $V/$name.t1
kill $P 2>/dev/null; sleep 3; kill -9 $P 2>/dev/null
