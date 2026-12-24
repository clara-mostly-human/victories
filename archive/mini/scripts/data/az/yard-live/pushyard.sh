#!/bin/sh
# pushyard.sh: push yard-live's replays (gz), setup.log (stderr) and yard-us.az to
# field-marshal/data-nets/scratch-b/yard-live/ on claude/project-thread-p5v4la: a first batch once
# 100 games are written, then the rest when the arena exits.
Y=/Volumes/Projects/victris/data/az/yard-live; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b/yard-live
push() {  # $1: message
  mkdir -p $W/$P
  find $Y/replays -name '*.jsonl' -mmin +1 | while read f; do b=$(basename $f); [ -s $W/$P/$b.gz ] || gzip -c $f > $W/$P/$b.gz; done
  cp $Y/arena.err $W/$P/setup.log; cp $Y/yard-us.az $W/$P/yard-us.az; cp $Y/live.json $W/$P/book.json; cp $Y/list.txt $W/$P/replay-list.txt
  [ -s $Y/arena.out ] && cp $Y/arena.out $W/$P/summary.txt
  cp /Volumes/Projects/victris-yard/arena-setup-log-stop.patch $W/$P/ 2>/dev/null
  n=$(ls $W/$P/*.jsonl.gz | wc -l | tr -d ' ')
  ( cd $W && git add $P && git add -f $P/setup.log && git commit -q -m "yard-live: the live bot v itself at live size from songbird's power pickups (1 tick back), $1: $n games

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): yard-live $1 ($n games)" >> $Y/pushc.log )
}
[ -n "$FIRST" ] && push "first batch"
while kill -0 $(cat $Y/arena.pid) 2>/dev/null; do sleep 60; done
sleep 5; push "all"
