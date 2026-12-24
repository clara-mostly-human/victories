#!/bin/sh
# Fill, store VERSION 7 (grow3 a0bf36f5e: a fingerprint of only what can still matter): songbird7.store from our games v
# songbird, 3 ticks; the open map (arena) only (the MacBook Air takes columns and pillars); outputs ${MAP}7.N. Plain build, 4 threads.
# Each (re)start runs the list from (highest list line seen in any ${MAP}7*.jsonl) - 16.
# Guard every 20 s: kill grow3 (TERM, KILL after 10 s) on batch.pause, or footprint > memlimit (MB, file, max 1500):
# then one thread fewer (not below 2). Every 5 min, positions with other_worth / held_other > 0 go to faults.txt (run
# carries on). "WRONG" in .err: the plain CPU build from then on. A non-zero exit stops the fill. Never SIGSTOP.
R=/Volumes/Projects/victris; cd $R
D=data/az/store-fill; BIN=$R/data/az/scratch-exact/grow3-bin/grow3-a0bf36f5e; GPUF=""
PAUSE=$R/data/run/batch.pause; CAP=250000000; TH=4
log() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*" >> $D/fill.log; }
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
memlim() { L=$(cat $D/memlimit 2>/dev/null || echo 1500); [ "$L" -gt 1500 ] 2>/dev/null && L=1500; echo ${L:-1500}; }
waitok() { while [ -e $PAUSE ] || [ $(swapmb) -ge 9728 ]; do sleep 60; done; }
for MAP in arena; do
  while :; do
    waitok
    N=1; while [ -e $D/${MAP}7.$N.jsonl ]; do N=$((N+1)); done
    S=$(python3 $D/fill_check.py start $MAP 7); TOTAL=$(wc -l < $D/$MAP.txt | tr -d ' ')
    tail -n +$S $D/$MAP.txt > $D/${MAP}-run.txt
    log "start ${MAP}7.$N $(basename $BIN) threads $TH swap $(swapmb)M list from line $S of $TOTAL"
    taskpolicy -b nice -n 15 $BIN --list $D/${MAP}-run.txt --all-ticks 1 --maxdist 6 --vs songbirdx_com --max 3 --bound 1 --budget 90 --entries 1500000 --one-bits 23 --threads $TH --store $D/songbird7.store --store-merge 1500000 --store-cap $CAP $GPUF --out $D/${MAP}7.$N.jsonl 2> $D/${MAP}7.$N.err < /dev/null > /dev/null &
    GP=$!; echo $GP > $D/grow3.pid; WHY=""; K=0
    while kill -0 $GP 2>/dev/null; do
      sleep 20; K=$((K+1))
      kill -0 $GP 2>/dev/null || break
      [ $((K % 15)) -eq 0 ] && F=$(python3 $D/fill_check.py faults $D/${MAP}7.$N.jsonl) && [ "$F" != 0 ] && log "faults: $F new in ${MAP}7.$N (faults.txt)"
      if [ -e $PAUSE ]; then WHY=pause
      elif grep -q WRONG $D/${MAP}7.$N.err; then WHY=wrong
      elif [ $(memmb $GP) -gt $(memlim) ]; then WHY=memory; fi
      if [ -n "$WHY" ]; then kill $GP; sleep 10; kill -9 $GP 2>/dev/null; break; fi
    done
    wait $GP 2>/dev/null; RC=$?
    F=$(python3 $D/fill_check.py faults $D/${MAP}7.$N.jsonl); [ "$F" != 0 ] && log "faults: $F new in ${MAP}7.$N (faults.txt)"
    if [ "$WHY" = pause ]; then log "killed ${MAP}7.$N: batch.pause"; continue; fi
    if [ "$WHY" = wrong ]; then log "killed ${MAP}7.$N: WRONG in .err: plain CPU build from now"; BIN=$BIN; GPUF=""; continue; fi
    if [ "$WHY" = memory ]; then log "killed ${MAP}7.$N: memory over $(memlim) MB at $TH threads"; [ $TH -gt 2 ] && TH=$((TH-1)); continue; fi
    if [ $RC -ne 0 ]; then log "STOP: ${MAP}7.$N exited $RC"; exit 1; fi
    log "done $MAP (${MAP}7.$N exit 0)"; break
  done
done
log "arena done (open map only)"
