#!/bin/sh
# Waits for batch.pause gone and swap < 7.5 GB, then runs the capped 5-tick job.
# Guard KILLS it if batch.pause appears or its memory footprint passes 1.5 GB.
cd /Volumes/Projects/victris/data/az/scratch-exact
PAUSE=$HOME/Projects/victris/data/run/batch.pause
P=/Volumes/Projects/victris-grow3/field-marshal/tools/grow3/positions-90.txt
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
while [ -e $PAUSE ] || [ $(swapmb) -ge 7680 ]; do sleep 60; done
echo "start $(date -u +%H:%M:%SZ) swap $(swapmb)M" >> run-5b.log
nice -n 15 ./grow3-bin/grow3-e311d21be --list list.txt --ticks positions-5b.txt --vs songbirdx_com --out vary5b.jsonl --vary 5 --vary-set small --budget 3600 --maxdist 6 --threads 2 --entries 1500000 > grow3-5b.log 2> grow3-5b.err < /dev/null &
GP=$!; echo $GP > grow3-5b.pid
while kill -0 $GP 2>/dev/null; do
  M=$(top -l 1 -pid $GP -stats mem | tail -1 | tr -d ' +-')
  case $M in *G) MB=$(echo "${M%G}*1024" | bc | cut -d. -f1);; *M) MB=${M%M};; *K) MB=0;; *) MB=0;; esac
  if [ -e $PAUSE ]; then kill $GP; echo "killed $(date -u +%H:%M:%SZ): batch.pause" >> run-5b.log; break; fi
  if [ "${MB:-0}" -gt 1536 ]; then kill $GP; echo "killed $(date -u +%H:%M:%SZ): memory ${MB}M" >> run-5b.log; break; fi
  sleep 15
done
wait $GP 2>/dev/null
echo "end $(date -u +%H:%M:%SZ)" >> run-5b.log
