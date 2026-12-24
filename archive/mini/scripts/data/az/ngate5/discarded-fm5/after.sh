#!/bin/sh
# Starts gate 5 once arena-fm has stopped (pushing fm's last net first); scores and pushes arena-r's
# n15 once arena-r has stopped, then gives gate 5 a third thread from its next set if load allows.
V=/Volumes/Projects/victris/data/az; N=$V/ngate5; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
log() { echo "$(date -u +%H:%M:%SZ) $*" >> $N/after.log; }
while pgrep -f "scratch-fm/fogloop.sh" >/dev/null; do sleep 30; done
touch $V/scratch-fm/STOPVK $V/scratch-fm/STOPPUSH
g=$(ls $V/scratch-fm/arena-fm | sed -n 's/^n\([0-9]*\)\.json$/\1/p' | sort -n | tail -1)
cd $W && cp $V/scratch-fm/arena-fm/n$g.json $D/arena-21-fm$g.json && git add $D/arena-21-fm$g.json && git commit -q -m "scratch-fm arena-21-fm$g (last net before stopping; unscored, n5 v K 58.0%)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
echo "$(date -u +%H:%M:%SZ) $(git -C $W rev-parse --short HEAD): arena-21-fm$g (last, unscored)" >> $V/scratch-fm/pushc.log
log "arena-fm stopped after gen $g; pushed fm$g; starting gate 5"
cd /Volumes/Projects/victris
nohup sh $N/run.sh > $N/run.log 2>&1 < /dev/null &
nohup sh $N/pushsets.sh > $N/pushsets.log 2>&1 < /dev/null &
while pgrep -f "scratch-ar/fogloop.sh" >/dev/null; do sleep 30; done
R=$V/scratch-ar/arena-r
if [ -s $R/n15.json ] && ! grep -q "^n15 v K" $R/vk.txt; then mkdir -p $R/d15; cp $R/n15.json $R/d15/arena-21.json; log "arena-r stopped; d15 made for vkar"; fi
until grep -q "arena-21-r15" $V/scratch-ar/pushc.log 2>/dev/null; do sleep 60; done
touch $V/scratch-ar/STOPVK $V/scratch-ar/STOPPUSH
log "arena-r n15 scored and pushed; arena-r done"
until [ "$(sysctl -n vm.loadavg | awk '{print ($3 < 10)}')" = 1 ]; do sleep 60; done
echo 3 > $N/threads; log "gate 5 threads file 3 (from its next set)"
