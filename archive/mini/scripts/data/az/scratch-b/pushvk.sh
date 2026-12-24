#!/bin/sh
# Once an hour: for columns-b and pillars-t (scratch-t), if the run's latest v K score (last line of
# <run>/vk.txt) is 48% or more, copy its newest net to the p5v4la worktree as
# field-marshal/data-nets/scratch-b/<map>-n<g>.json and push only those files to
# claude/project-thread-p5v4la (pillars-t nets as pillars-21-t<g>.json: its generations restart at 0). One line a push in pushvk.log. Stops on STOPPUSH.
B=/Volumes/Projects/victris/data/az/scratch-b; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
while [ ! -e $B/STOPPUSH ]; do
  sleep 3600
  cd $W || exit 1
  added=""
  for pair in $B/columns-b:columns-21 /Volumes/Projects/victris/data/az/scratch-t/pillars-t:pillars-21; do
    rd=${pair%%:*}; map=${pair##*:}; tag=n; [ "$(basename $rd)" = pillars-t ] && tag=t
    vk=$(tail -1 $rd/vk.txt 2>/dev/null | sed 's/.*A scores \([0-9.]*\)%.*/\1/')
    [ -n "$vk" ] && awk -v v=$vk 'BEGIN{exit !(v>=48)}' || continue
    g=$(ls $rd | sed -n 's/^n\([0-9]*\)\.json$/\1/p' | sort -n | tail -1)
    [ -n "$g" ] && [ ! -e $D/$map-$tag$g.json ] || continue
    cp $rd/n$g.json $D/$map-$tag$g.json && git add $D/$map-$tag$g.json && added="$added $map-$tag$g (last v K ${vk}%)"
  done
  if [ -n "$added" ]; then
    git commit -q -m "scratch-b newest nets:$added

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
    for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  fi
  echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD):${added:- nothing qualified}" >> $B/pushvk.log
done
