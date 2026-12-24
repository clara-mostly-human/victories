#!/bin/sh
# Every 30 minutes: copy the newest net of columns-b and pillars-b into the p5v4la worktree's
# field-marshal/data-nets/scratch-b/<map>-n<g>.json and push only those files to
# claude/project-thread-p5v4la. One line a push in pushnets.log. Stops on STOPPUSH.
B=/Volumes/Projects/victris/data/az/scratch-b; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
while [ ! -e $B/STOPPUSH ]; do
  sleep 1800
  cd $W || exit 1
  added=""
  for pair in columns-b:columns-21 pillars-b:pillars-21; do
    run=${pair%%:*}; map=${pair##*:}
    g=$(ls $B/$run | sed -n 's/^n\([0-9]*\)\.json$/\1/p' | sort -n | tail -1)
    [ -n "$g" ] || continue
    best=$(ls $B/$run | sed -n 's/^eval\([0-9]*\)\.txt$/\1/p' | sort -n | tail -1)
    sc=$(sed -n 1p $B/$run/eval$best.txt 2>/dev/null | sed 's/.*A scores \([0-9.]*\)%.*/\1/')
    [ -e $D/$map-n$g.json ] && continue
    cp $B/$run/n$g.json $D/$map-n$g.json && git add $D/$map-n$g.json && added="$added $map-n$g (n$best ${sc}%)"
  done
  if [ -n "$added" ]; then
    git commit -q -m "scratch-b newest nets:$added

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
    for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD):$added" >> $B/pushnets.log
  fi
done
