#!/bin/sh
# Gate 5 (A = plain live playbook with the cloud net fw5, sha256 2a474339f2a8aa7b, as the arena-21 net;
# B = the live bot), from 17:56Z: set 1 (seed 900000) on 2 threads at once; half-time push of its first
# 60 games; set 2 (901000) on gate 4's 3 threads when gate 4's set 3 ends; set 3 (902000) follows
# whichever of sets 1 and 2 ends first, on that set's threads.
V=/Volumes/Projects/victris/data/az; N=$V/ngate5; W=/Volumes/Projects/victris-fog; D=field-marshal/data-nets/scratch-b
cd $N
runset() { s=$1; T=$2; mkdir -p replays-$s; t0=$(date +%s); echo "set $s started $(date -u +%H:%M:%SZ) on $T threads" >> done.txt
  env ARENA_MAPS=arena-21 ARENA_REPLAYS=$N/replays-$s nice -n 15 ./arena --pairs 60 --seed $s --threads $T --a a.json --b b.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt; }
( until [ "$(ls replays-900000 | wc -l)" -ge 60 ]; do sleep 60; done
  P=$W/$D/gate5-900000-part1; mkdir -p $P; for f in $(ls replays-900000 | head -60); do gzip -c replays-900000/$f > $P/$f.gz; done
  tmp=$N/part1-list; rm -rf $tmp; mkdir -p $tmp; for f in $(ls replays-900000 | head -60); do cp replays-900000/$f $tmp/; done
  echo "gate 5 set 900000, first 60 finished games at $(date -u +%H:%M:%SZ): $(sh $N/wld.sh $tmp) (A = live playbook with the cloud net fw5, B = live bot)" > $P/summary.txt
  cd $W && git add $D/gate5-900000-part1 && git commit -q -m "gate 5 set 900000 half time: 60 replays, $(sh $N/wld.sh $tmp)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  echo "$(date -u +%H:%M:%SZ) $(git -C $W rev-parse --short HEAD): gate5-900000-part1 ($(sh $N/wld.sh $tmp))" >> $N/pushc.log ) &
( runset 900000 2 ) &
( until grep -q "arena-21-r15" $V/scratch-ar/pushc.log 2>/dev/null; do sleep 60; done; touch $V/scratch-ar/STOPVK $V/scratch-ar/STOPPUSH; echo "$(date -u +%H:%M:%SZ) arena-r n15 pushed; its scorer and pusher stopped" >> $N/after.log ) &
until grep -q "set 902000 done" $V/ngate4/done.txt 2>/dev/null; do sleep 30; done
( runset 901000 3 ) &
sleep 5
until grep -q "set 900000 done\|set 901000 done" done.txt; do sleep 30; done
if grep -q "set 900000 done" done.txt; then T=2; else T=3; fi
runset 902000 $T
wait
