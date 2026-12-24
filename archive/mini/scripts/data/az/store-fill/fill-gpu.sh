#!/bin/sh
# GPU build of the fill: songbird5.store from our games v songbird, 3 ticks; outputs ${MAP}5g.N.
# Each (re)start runs the list from (highest list line seen in any ${MAP}5*.jsonl) - 16; finished games are not replayed.
# Guard every 20 s: kill grow3 (TERM, KILL after 10 s) on batch.pause, or footprint > memlimit (MB, file, max 1500):
# then restart with one thread fewer (not below 5). Every 5 min, positions with other_worth / held_other > 0 go to
# faults.txt (the run carries on). "WRONG" in .err or a non-zero exit: back to fill.sh, the CPU build. Never SIGSTOP.
R=/Volumes/Projects/victris; cd $R
D=data/az/store-fill; BIN=$R/data/gpu-bin/grow3-gpu-09174179b
PAUSE=$R/data/run/batch.pause; CAP=250000000; TH=8
log() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*" >> $D/fill.log; }
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
memlim() { L=$(cat $D/memlimit 2>/dev/null || echo 1500); [ "$L" -gt 1500 ] 2>/dev/null && L=1500; echo ${L:-1500}; }
waitok() { while [ -e $PAUSE ] || [ $(swapmb) -ge 9728 ]; do sleep 60; done; }
back() { log "$1: back to the CPU build"; exec ./$D/fill.sh; }
for MAP in arena columns pillars; do
  while :; do
    waitok
    N=1; while [ -e $D/${MAP}5g.$N.jsonl ]; do N=$((N+1)); done
    S=$(python3 $D/fill_check.py start $MAP); TOTAL=$(wc -l < $D/$MAP.txt | tr -d ' ')
    tail -n +$S $D/$MAP.txt > $D/${MAP}-run.txt
    log "start ${MAP}5g.$N gpu threads $TH swap $(swapmb)M list from line $S of $TOTAL"
    taskpolicy -b nice -n 15 $BIN --list $D/${MAP}-run.txt --all-ticks 1 --maxdist 6 --vs songbirdx_com --max 3 --bound 1 --budget 90 --entries 750000 --threads $TH --store $D/songbird5.store --store-merge 1500000 --store-cap $CAP --gpu 1 --gpu-backlog 1000000000000 --gpu-check 20000 --out $D/${MAP}5g.$N.jsonl 2> $D/${MAP}5g.$N.err < /dev/null > /dev/null &
    GP=$!; echo $GP > $D/grow3.pid; WHY=""; K=0
    while kill -0 $GP 2>/dev/null; do
      sleep 20; K=$((K+1))
      [ $((K % 15)) -eq 0 ] && F=$(python3 $D/fill_check.py faults $D/${MAP}5g.$N.jsonl) && [ "$F" != 0 ] && log "faults: $F new in ${MAP}5g.$N (faults.txt)"
      kill -0 $GP 2>/dev/null || break
      if [ -e $PAUSE ]; then WHY=pause
      elif grep -q WRONG $D/${MAP}5g.$N.err; then WHY=wrong
      elif [ $(memmb $GP) -gt $(memlim) ]; then WHY=memory; fi
      if [ -n "$WHY" ]; then kill $GP; sleep 10; kill -9 $GP 2>/dev/null; break; fi
    done
    wait $GP 2>/dev/null; RC=$?
    if [ "$WHY" = pause ]; then log "killed ${MAP}5g.$N: batch.pause"; continue; fi
    if [ "$WHY" = wrong ]; then back "killed ${MAP}5g.$N: WRONG in .err"; fi
    if [ "$WHY" = memory ]; then
      log "killed ${MAP}5g.$N: memory over $(memlim) MB at $TH threads"
      [ $TH -gt 5 ] && TH=$((TH-1)); continue
    fi
    if [ $RC -ne 0 ]; then back "${MAP}5g.$N exited $RC"; fi
    F=$(python3 $D/fill_check.py faults $D/${MAP}5g.$N.jsonl); [ "$F" != 0 ] && log "faults: $F new in ${MAP}5g.$N (faults.txt)"
    log "done $MAP (${MAP}5g.$N exit 0)"; break
  done
done
log "all maps done"
