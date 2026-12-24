#!/bin/sh
# 5-tick answers for every close position of our pillars games against songbird (grow3 c4fbdf637), own store pillars5.store.
# Outputs pillars5.N.jsonl, log fill5.log. Each (re)start runs pillars.txt less the games already finished (fill5_rest.py).
# Background class (taskpolicy -b, nice 19). Threads: TH0 (default 4).
# Guard every 20 s: kill grow3 (TERM, KILL after 10 s) on batch.pause, or footprint > memlimit (MB, file, max 5000):
# then one thread fewer (not below 2). Every 5 min, other_worth / held_other > 0 go to faults.txt (run goes on).
# A non-zero exit stops the fill. Never SIGSTOP.
R=/Volumes/Projects/victris; cd $R
D=data/az/store-fill; BIN=$R/data/az/scratch-exact/grow3-bin/grow3-c4fbdf637; SLABS=${SLABS:-"--slabs 0"}
PAUSE=$R/data/run/batch.pause; TH=${TH0:-4}
log() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*" >> $D/fill5.log; }
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
memlim() { L=$(cat $D/memlimit 2>/dev/null || echo 1500); [ "$L" -gt 5000 ] 2>/dev/null && L=5000; echo ${L:-1500}; }
waitok() { while [ -e $PAUSE ] || [ $(swapmb) -ge 9728 ]; do sleep 60; done; }
while :; do
  waitok
  N=1; while [ -e $D/pillars5.$N.jsonl ]; do N=$((N+1)); done
  python3 $D/fill5_rest.py > $D/pillars5-run.txt; LEFT=$(wc -l < $D/pillars5-run.txt | tr -d ' ')
  [ "$LEFT" -eq 0 ] && { log "pillars5 list done"; break; }
  log "start pillars5.$N $(basename $BIN) $SLABS threads $TH swap $(swapmb)M games left $LEFT"
  taskpolicy -b nice -n 19 $BIN --list $D/pillars5-run.txt --all-ticks 1 --maxdist 6 --max 5 --bound 1 $SLABS --vs songbirdx_com --entries 1500000 --threads $TH --budget 20 --one-bits 23 --near-bits 23 --store $D/pillars5.store --store-min 4 --store-merge 2000000 --pairs 0 --out $D/pillars5.$N.jsonl 2> $D/pillars5.$N.err < /dev/null > /dev/null &
  GP=$!; echo $GP > $D/grow3-5.pid; WHY=""; K=0
  while kill -0 $GP 2>/dev/null; do
    sleep 20; K=$((K+1))
    kill -0 $GP 2>/dev/null || break
    [ $((K % 15)) -eq 0 ] && F=$(python3 $D/fill_check.py faults $D/pillars5.$N.jsonl) && [ "$F" != 0 ] && log "faults: $F new in pillars5.$N"
    if [ -e $PAUSE ]; then WHY=pause
    elif [ $(memmb $GP) -gt $(memlim) ]; then WHY=memory; fi
    if [ -n "$WHY" ]; then kill $GP; sleep 10; kill -9 $GP 2>/dev/null; break; fi
  done
  wait $GP 2>/dev/null; RC=$?
  F=$(python3 $D/fill_check.py faults $D/pillars5.$N.jsonl); [ "$F" != 0 ] && log "faults: $F new in pillars5.$N"
  if [ "$WHY" = pause ]; then log "killed pillars5.$N: batch.pause"; continue; fi
  if [ "$WHY" = memory ]; then log "killed pillars5.$N: memory over $(memlim) MB at $TH threads"; [ $TH -gt 2 ] && TH=$((TH-1)); continue; fi
  if [ $RC -ne 0 ]; then log "STOP: pillars5.$N exited $RC"; exit 1; fi
  log "done pillars5.$N (exit 0)"
done
