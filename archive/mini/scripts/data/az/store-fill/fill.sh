#!/bin/sh
# Fills songbird5.store from our games v songbird, 3 ticks; one grow3 at a time; arena, columns, pillars.
# Each (re)start runs the list from (highest list line seen in any ${MAP}5*.jsonl) - 16.
# Guard: every 20 s kill grow3 (TERM, KILL after 10 s) on batch.pause or footprint > 1.5 GB; never SIGSTOP.
R=/Volumes/Projects/victris; cd $R
D=data/az/store-fill; BIN=$R/data/az/scratch-exact/grow3-bin/grow3-c77a7f0ae
PAUSE=$R/data/run/batch.pause; CAP=250000000; TH=4; MEMKILLS=0
log() { echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) $*" >> $D/fill.log; }
swapmb() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+)M.*/\1/' | cut -d. -f1; }
memmb() { M=$(top -l 1 -pid $1 -stats mem | tail -1 | tr -d ' +-'); case $M in *G) echo "${M%G}*1024" | bc | cut -d. -f1;; *M) echo ${M%M} | cut -d. -f1;; *) echo 0;; esac; }
waitok() { while [ -e $PAUSE ] || [ $(swapmb) -ge 9728 ]; do sleep 60; done; }
for MAP in arena columns pillars; do
  while :; do
    waitok
    N=1; while [ -e $D/${MAP}5.$N.jsonl ]; do N=$((N+1)); done
    S=$(python3 $D/fill_check.py start $MAP); TOTAL=$(wc -l < $D/$MAP.txt | tr -d ' ')
    tail -n +$S $D/$MAP.txt > $D/${MAP}-run.txt
    log "start ${MAP}5.$N threads $TH swap $(swapmb)M list from line $S of $TOTAL"
    taskpolicy -b nice -n 15 $BIN --list $D/${MAP}-run.txt --all-ticks 1 --maxdist 6 --vs songbirdx_com --max 3 --bound 1 --budget 90 --entries 1500000 --threads $TH --store $D/songbird5.store --store-merge 1500000 --store-cap $CAP --out $D/${MAP}5.$N.jsonl 2> $D/${MAP}5.$N.err < /dev/null > /dev/null &
    GP=$!; echo $GP > $D/grow3.pid; WHY=""
    while kill -0 $GP 2>/dev/null; do
      sleep 20
      kill -0 $GP 2>/dev/null || break
      if [ -e $PAUSE ]; then WHY=pause; elif [ $(memmb $GP) -gt 700 ]; then WHY=memory; fi
      if [ -n "$WHY" ]; then kill $GP; sleep 10; kill -9 $GP 2>/dev/null; break; fi
    done
    wait $GP 2>/dev/null; RC=$?
    if [ "$WHY" = pause ]; then log "killed ${MAP}5.$N: batch.pause"; continue; fi
    if [ "$WHY" = memory ]; then
      MEMKILLS=$((MEMKILLS+1)); log "killed ${MAP}5.$N: memory"
      if [ $MEMKILLS -ge 2 ]; then log "STOP: killed for memory twice"; exit 1; fi
      TH=3; continue
    fi
    if [ $RC -ne 0 ]; then log "STOP: ${MAP}5.$N exited $RC"; exit 1; fi
    log "done $MAP (${MAP}5.$N exit 0)"; break
  done
done
log "all maps done"
