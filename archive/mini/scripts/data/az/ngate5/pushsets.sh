#!/bin/sh
# After each set of gate 5: gzip its replays and push them as field-marshal/data-nets/scratch-b/gate5-<seed>/
N=/Volumes/Projects/victris/data/az/ngate5; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
for s in 900000 901000 902000; do
  until grep -q "set $s done" $N/done.txt 2>/dev/null; do sleep 60; done
  mkdir -p $W/$D/gate5-$s
  for f in $N/replays-$s/*; do b=$(basename $f); case $b in *.gz) cp $f $W/$D/gate5-$s/;; *) gzip -c $f > $W/$D/gate5-$s/$b.gz;; esac; done
  cp $N/set$s.txt $W/$D/gate5-$s/summary.txt
  cd $W && git add $D/gate5-$s && git commit -q -m "gate 5 set $s: the cloud net fw5 v the live bot at live size on arena-21, replays ($(ls $N/replays-$s | wc -l | tr -d ' ') games) and summary

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  echo "$(date -u +%H:%M:%SZ) $(git -C $W rev-parse --short HEAD): gate5-$s ($(ls $N/replays-$s | wc -l | tr -d ' ') replays)" >> $N/pushc.log
done
