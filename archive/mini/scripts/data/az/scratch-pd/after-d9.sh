#!/bin/sh
# After columns-d stops (gen 9 done, d9 pushed), continue pillars-d if load is under 10. If the guard
# fires after that, pause pillars-d again until gate 4's first set is done, then continue it.
V=/Volumes/Projects/victris/data/az; PD=$V/scratch-pd; P=/Volumes/Projects/victris/data/run/batch.pause
log() { echo "$(date -u +%H:%M:%SZ) $*" >> $PD/PAUSED.txt; }
while pgrep -f "scratch-d/fogloop.sh" >/dev/null; do sleep 30; done
until grep -q "columns-21-d9" $V/scratch-d/pushd.log 2>/dev/null; do sleep 30; done
until [ "$(sysctl -n vm.loadavg | awk '{print ($2 < 10)}')" = 1 ]; do sleep 60; done
kill -CONT $(cat $PD/SIGSTOPPED-pids.txt) 2>/dev/null; log "continued (columns-d stopped after d9, load $(sysctl -n vm.loadavg))"
sleep 120
while ! grep -q "set 900000 done" $V/ngate4/done.txt 2>/dev/null; do
  if [ -e $P ]; then
    pids="$(pgrep -f 'scratch-pd/fogloop.sh' | tr '\n' ' ')"
    for l in $pids; do pids="$pids $(pgrep -P $l | tr '\n' ' ')"; done
    for p in $(ps -axo pid,command | grep 'scratch-roam/bin/arena\|aztrain' | grep -v grep | awk '{print $1}'); do lsof -p $p 2>/dev/null | grep -q "scratch-pd/pillars-d/" && pids="$pids $p"; done
    kill -STOP $pids 2>/dev/null; echo "$pids" > $PD/SIGSTOPPED-pids.txt; log "paused again (guard fired: $(cat $P)); stays paused until gate 4 set 1 is done"
    until grep -q "set 900000 done" $V/ngate4/done.txt 2>/dev/null; do sleep 60; done
    kill -CONT $(cat $PD/SIGSTOPPED-pids.txt) 2>/dev/null; log "continued after gate 4 set 1"
    exit 0
  fi
  sleep 20
done
