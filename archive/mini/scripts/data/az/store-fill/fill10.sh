#!/bin/sh
# Fill, store VERSION 10 (grow3 73ea319a5: shot list fixed; real moves graded, --grade 7): every10.store, open map,
# games 300 down to 261 of arena.txt, then 199, 198, ... down (the Air comes up from 1; the cloud has 200-260). Outputs arena10.N.jsonl.
# Each (re)start runs the list less the games already finished (fill10_rest.py).
# Guard every 20 s: kill grow3 (TERM, KILL after 10 s) on batch.pause, or footprint > memlimit (MB, file, max 3000):
# then one thread fewer (not below 2). Every 5 min, other_worth / held_other > 0 go to faults.txt (run goes on).
# A non-zero exit stops the fill. Never SIGSTOP.
R=/Volumes/Projects/victris; cd $R
D=data/az/store-fill; BIN=$R/data/az/scratch-exact/grow3-bin/grow3-73ea319a5
PAUSE=$R/data/run/batch.pause; TH=${TH0:-3}
log() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*" >> $D/fill.log; }
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
memlim() { L=$(cat $D/memlimit 2>/dev/null || echo 1500); [ "$L" -gt 5000 ] 2>/dev/null && L=5000; echo ${L:-1500}; }
waitok() { while [ -e $PAUSE ] || [ $(swapmb) -ge 9728 ]; do sleep 60; done; }
while :; do
  waitok
  N=1; while [ -e $D/arena10.$N.jsonl ]; do N=$((N+1)); done
  python3 $D/fill10_rest.py > $D/arena10-run.txt; LEFT=$(wc -l < $D/arena10-run.txt | tr -d ' ')
  [ "$LEFT" -eq 0 ] && { log "arena10 list done"; break; }
  log "start arena10.$N $(basename $BIN) threads $TH swap $(swapmb)M games left $LEFT"
  taskpolicy -b nice -n 15 $BIN --list $D/arena10-run.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --entries 1500000 --threads $TH --budget 90 --one-bits 23 --near-bits 22 --grade 7 --store $D/every10.store --store-min 2 --store-merge 300000 --pairs 0 --out $D/arena10.$N.jsonl 2> $D/arena10.$N.err < /dev/null > /dev/null &
  GP=$!; echo $GP > $D/grow3.pid; WHY=""; K=0; AL=0
  while kill -0 $GP 2>/dev/null; do
    sleep 20; K=$((K+1))
    kill -0 $GP 2>/dev/null || break
    A=$(grep -c "^GRADE ALARM" $D/arena10.$N.err); [ "$A" -gt "${AL:-0}" ] && { log "GRADE ALARM: $A lines in arena10.$N.err"; AL=$A; }
    [ $((K % 15)) -eq 0 ] && F=$(python3 $D/fill_check.py faults $D/arena10.$N.jsonl) && [ "$F" != 0 ] && log "faults: $F new in arena10.$N (faults.txt)"
    if [ -e $PAUSE ]; then WHY=pause
    elif [ $(memmb $GP) -gt $(memlim) ]; then WHY=memory; fi
    if [ -n "$WHY" ]; then kill $GP; sleep 10; kill -9 $GP 2>/dev/null; break; fi
  done
  wait $GP 2>/dev/null; RC=$?
  F=$(python3 $D/fill_check.py faults $D/arena10.$N.jsonl); [ "$F" != 0 ] && log "faults: $F new in arena10.$N (faults.txt)"
  if [ "$WHY" = pause ]; then log "killed arena10.$N: batch.pause"; continue; fi
  if [ "$WHY" = memory ]; then log "killed arena10.$N: memory over $(memlim) MB at $TH threads"; [ $TH -gt 2 ] && TH=$((TH-1)); continue; fi
  if [ $RC -ne 0 ]; then log "STOP: arena10.$N exited $RC"; exit 1; fi
  log "done arena10.$N (exit 0)"
done
