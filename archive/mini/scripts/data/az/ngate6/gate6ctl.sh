#!/bin/sh
# Gate 6 = gate 5 with arena-h n5 (arena-21-h5.json, 1558e7efc, sha256 21bc32156961716d, 635 inputs) as
# A's arena-21 net. Set 900000 starts on 2 threads when gate 5's set 900000 ends; set 901000 on 3 threads
# when gate 5's set 901000 ends. Half-time push of set 900000's first 60 games; full push per set.
V=/Volumes/Projects/victris/data/az; N=$V/ngate6; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
cd $N
runset() { s=$1; T=$2; mkdir -p replays-$s; t0=$(date +%s); echo "set $s started $(date -u +%H:%M:%SZ) on $T threads" >> done.txt
  env ARENA_MAPS=arena-21 ARENA_REPLAYS=$N/replays-$s nice -n 15 ./arena --pairs 60 --seed $s --threads $T --a a.json --b b.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
  Q=$W/$D/gate6-$s; mkdir -p $Q
  for f in replays-$s/*; do gzip -c $f > $Q/$(basename $f).gz; done; cp set$s.txt $Q/summary.txt
  ( cd $W && git add $D/gate6-$s && git commit -q -m "gate 6 set $s: arena-h n5 v the live bot at live size on arena-21, replays ($(ls $N/replays-$s | wc -l | tr -d ' ') games) and summary ($(sed -n 1p $N/set$s.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): gate6-$s" >> $N/pushc.log ); }
( until grep -q "set 900000 done" $V/ngate5/done.txt 2>/dev/null; do sleep 30; done; runset 900000 2 ) &
( until grep -q "set 901000 done" $V/ngate5/done.txt 2>/dev/null; do sleep 30; done; runset 901000 3 ) &
( until [ "$(ls replays-900000 2>/dev/null | wc -l)" -ge 60 ]; do sleep 60; done
  P=$W/$D/gate6-900000-part1; mkdir -p $P; tmp=$N/part1-list; mkdir -p $tmp
  for f in $(ls replays-900000 | head -60); do gzip -c replays-900000/$f > $P/$f.gz; cp replays-900000/$f $tmp/; done
  echo "gate 6 set 900000, first 60 finished games at $(date -u +%H:%M:%SZ): $(sh $N/wld.sh $tmp) (A = live playbook with arena-h n5, B = live bot)" > $P/summary.txt
  cd $W && git add $D/gate6-900000-part1 && git commit -q -m "gate 6 set 900000 half time: 60 replays, $(sh $N/wld.sh $tmp)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  echo "$(date -u +%H:%M:%SZ) $(git -C $W rev-parse --short HEAD): gate6-900000-part1 ($(sh $N/wld.sh $tmp))" >> $N/pushc.log ) &
wait
