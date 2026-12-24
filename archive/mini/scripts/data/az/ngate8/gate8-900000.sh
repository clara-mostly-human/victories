#!/bin/sh
# Gate 8 = gate 6 with the widened net w128 (candidates/arena-21-w128.json, zyoe7q 6de0e394d, sha256 72dbd02c4264, 635 inputs, 128x64) as
# A's arena-21 net: the live book (195,000 lines, 600 ms, ponder 32000) on that net v the live book on the
# live nets, arena-21, two sets of 60 pairs (120 games) on seeds 900000 and 901000, replays pushed per set to
# scratch-b/gate8-<seed>/ and a half-time push of set 900000's first 60 games. STAGED, not started:
#   gate8-900000.sh: set 900000 only (coordinator 22:22Z; set 901000 waits for word): sh gate8-900000.sh THREADS
V=/Volumes/Projects/victris/data/az; N=$V/ngate8; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
cd $N
runset() { s=$1; T=$2; mkdir -p replays-$s; t0=$(date +%s); echo "set $s started $(date -u +%H:%M:%SZ) on $T threads" >> done.txt
  env ARENA_MAPS=arena-21 ARENA_REPLAYS=$N/replays-$s nice -n 15 ./arena --pairs 60 --seed $s --threads $T --a a.json --b b.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
  Q=$W/$D/gate8-$s; mkdir -p $Q
  for f in replays-$s/*; do gzip -c $f > $Q/$(basename $f).gz; done; cp set$s.txt $Q/summary.txt
  ( cd $W && git add $D/gate8-$s && git commit -q -m "gate 8 set $s: w128 v the live bot at live size on arena-21, replays ($(ls $N/replays-$s | wc -l | tr -d ' ') games) and summary ($(sed -n 1p $N/set$s.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): gate8-$s" >> $N/pushc.log ); }
runset 900000 ${1:-2} &
( until [ "$(ls replays-900000 2>/dev/null | wc -l)" -ge 60 ]; do sleep 60; done
  P=$W/$D/gate8-900000-part1; mkdir -p $P; tmp=$N/part1-list; mkdir -p $tmp
  for f in $(ls replays-900000 | head -60); do gzip -c replays-900000/$f > $P/$f.gz; cp replays-900000/$f $tmp/; done
  echo "gate 8 set 900000, first 60 finished games at $(date -u +%H:%M:%SZ): $(sh $N/wld.sh $tmp) (A = live playbook with w128, B = live bot)" > $P/summary.txt
  cd $W && git add $D/gate8-900000-part1 && git commit -q -m "gate 8 set 900000 half time: 60 replays, $(sh $N/wld.sh $tmp)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  echo "$(date -u +%H:%M:%SZ) $(git -C $W rev-parse --short HEAD): gate8-900000-part1 ($(sh $N/wld.sh $tmp))" >> $N/pushc.log ) &
wait
