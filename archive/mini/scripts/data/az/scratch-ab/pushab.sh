#!/bin/sh
# Pushes arena-b's n5 once and every 10th generation's net as
# field-marshal/data-nets/scratch-b/arena-21-b<g>.json to claude/project-thread-p5v4la, only that
# file, with its v K at 800 where already scored. Log: pushc.log. Stops on STOPPUSH.
C=/Volumes/Projects/victris/data/az/scratch-ab; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
g=5
while [ ! -e $C/STOPPUSH ]; do
  if [ -s $C/arena-b/n$g.json ]; then
    sleep 1800  # give the scorer time to score it first (about 15-25 min)
    cd $W || exit 1
    if [ ! -e $D/arena-21-b$g.json ]; then
      vk=$(grep "^n$g v K" $C/arena-b/vk.txt | sed 's/.*A scores \([0-9.]*\)%.*/\1/')
      cp $C/arena-b/n$g.json $D/arena-21-b$g.json && git add $D/arena-21-b$g.json
      git commit -q -m "scratch-ab arena-21-b$g (from blank, 800-line lessons; v K at 800 lines ${vk}%)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
      for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
      echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-21-b$g (v K at 800 ${vk}%)" >> $C/pushc.log
    fi
    if [ $g -eq 5 ]; then g=10; else g=$((g+10)); fi
  else
    sleep 60
  fi
done
