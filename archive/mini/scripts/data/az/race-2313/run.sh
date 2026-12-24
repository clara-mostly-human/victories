#!/bin/zsh
# usage: run.sh NAME SECS THREADS [extra]: the fill's setup on 24 games, own scratch store, stopped after SECS
S=/private/tmp/claude-501/s/934884134963/scratchpad; R=$S/race
name=$1; secs=$2; t=$3; shift 3
cd /Volumes/Projects/victris
rm -f $R/$name.store*
date +%s > $R/$name.t0
taskpolicy -b nice -n 15 $S/bin/grow3-gpu9 --list $R/g24.txt --all-ticks 1 --maxdist 6 --vs songbirdx_com --max 3 --bound 1 --store-min 2 --budget 90 --entries 1500000 --threads $t --store $R/$name.store --out $R/$name.jsonl "$@" > $R/$name.err 2>&1 &
P=$!
for i in $(seq 1 $((secs/5))); do
  sleep 5
  kill -0 $P 2>/dev/null || break
  ps -o %cpu= -p $P >> $R/$name.cpu
  L=$(sysctl -n vm.loadavg | awk '{print $2}')
  echo "$L" >> $R/$name.load
  if [ $(echo "$L > 11.8" | bc) -eq 1 ]; then echo "aborted at load $L" >> $R/$name.err; break; fi
done
date +%s > $R/$name.t1
kill $P 2>/dev/null; sleep 2; kill -9 $P 2>/dev/null
