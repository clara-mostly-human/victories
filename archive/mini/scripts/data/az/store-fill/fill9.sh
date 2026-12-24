#!/bin/sh
# Fill, store VERSION 9 (grow3 227802eda: every shot the rules allow; real moves graded): every9.store, open map,
# games 300 down to 261 of arena.txt, then 199, 198, ... down (the Air comes up from 1; the cloud has 200-260). Outputs arena9.N.jsonl.
# Each (re)start runs the list less the games already finished (fill9_rest.py).
# Guard every 20 s: kill grow3 (TERM, KILL after 10 s) on batch.pause, or footprint > memlimit (MB, file, max 3000):
# then one thread fewer (not below 2). Every 5 min, other_worth / held_other > 0 go to faults.txt (run goes on).
# A non-zero exit stops the fill. Never SIGSTOP.
R=/Volumes/Projects/victris; cd $R
D=data/az/store-fill; BIN=$R/data/az/scratch-exact/grow3-bin/grow3-227802eda
PAUSE=$R/data/run/batch.pause; TH=4
log() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*" >> $D/fill.log; }
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
memlim() { L=$(cat $D/memlimit 2>/dev/null || echo 1500); [ "$L" -gt 3000 ] 2>/dev/null && L=3000; echo ${L:-1500}; }
waitok() { while [ -e $PAUSE ] || [ $(swapmb) -ge 9728 ]; do sleep 60; done; }
while :; do
  waitok
  N=1; while [ -e $D/arena9.$N.jsonl ]; do N=$((N+1)); done
  python3 $D/fill9_rest.py > $D/arena9-run.txt; LEFT=$(wc -l < $D/arena9-run.txt | tr -d ' ')
  [ "$LEFT" -eq 0 ] && { log "arena9 list done"; break; }
  log "start arena9.$N $(basename $BIN) threads $TH swap $(swapmb)M games left $LEFT"
  taskpolicy -b nice -n 15 $BIN --list $D/arena9-run.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --entries 1500000 --threads $TH --budget 90 --one-bits 23 --near-bits 22 --grade 1 --store $D/every9.store --store-min 2 --store-merge 3000000 --pairs 0 --out $D/arena9.$N.jsonl 2> $D/arena9.$N.err < /dev/null > /dev/null &
  GP=$!; echo $GP > $D/grow3.pid; WHY=""; K=0
  while kill -0 $GP 2>/dev/null; do
    sleep 20; K=$((K+1))
    kill -0 $GP 2>/dev/null || break
    [ $((K % 15)) -eq 0 ] && F=$(python3 $D/fill_check.py faults $D/arena9.$N.jsonl) && [ "$F" != 0 ] && log "faults: $F new in arena9.$N (faults.txt)"
    if [ -e $PAUSE ]; then WHY=pause
    elif [ $(memmb $GP) -gt $(memlim) ]; then WHY=memory; fi
    if [ -n "$WHY" ]; then kill $GP; sleep 10; kill -9 $GP 2>/dev/null; break; fi
  done
  wait $GP 2>/dev/null; RC=$?
  F=$(python3 $D/fill_check.py faults $D/arena9.$N.jsonl); [ "$F" != 0 ] && log "faults: $F new in arena9.$N (faults.txt)"
  if [ "$WHY" = pause ]; then log "killed arena9.$N: batch.pause"; continue; fi
  if [ "$WHY" = memory ]; then log "killed arena9.$N: memory over $(memlim) MB at $TH threads"; [ $TH -gt 2 ] && TH=$((TH-1)); continue; fi
  if [ $RC -ne 0 ]; then log "STOP: arena9.$N exited $RC"; exit 1; fi
  log "done arena9.$N (exit 0)"
done
