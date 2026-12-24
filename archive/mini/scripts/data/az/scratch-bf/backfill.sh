#!/bin/sh
# backfill.sh (coordinator 19:44Z): complete the drawn/fixed table for nets scored one way only; one set at a
# time on 3 threads beside training, seeds 900000, 100 pairs, scratch-fm/bin, ARENA_CLOCK 20.
V=/Volumes/Projects/victris/data/az; B=$V/scratch-bf; TPL=$V/scratch-adm2/tpl.json; A=$V/scratch-fm/bin/arena
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
books() { X=$1; NET=$2; LIVE=$3; m=$4; mkdir -p $X/replays
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$NET\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json
  if [ $m = b ]; then for k in a b; do python3 -c "
import json; d=json.load(open('$X/$k.json')); [d.pop(x,None) for x in ('tree_pv_wander','tree_pv_wander_seed','tree_pv_roam')]; json.dump(d,open('$X/$k.json','w'))"; done; fi; }
runset() { NAME=$1; NET=$2; LIVE=$3; m=$4; WHAT=$5; X=$B/$NAME; books $X $NET $LIVE $m
  while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
  env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed 900000 --threads 3 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  python3 $V/scratch-ax/chunks.py $X/replays 900000 > $X/chunks.txt
  echo "$(date -u +%H:%M:%SZ) $NAME: $(sed -n 1p $X/eval.txt)" >> $B/done.txt
  Q=$W/$P/$NAME; mkdir -p $Q
  for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/$NAME && git commit -q -m "$WHAT v live at 3,200 lines, seeds 900000, $([ $m = a ] && echo drawn || echo fixed) openings: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): $NAME" >> $B/pushc.log ); }
runset arena-x10-vlive-wander $V/scratch-ax/arena-x/d10 $V/scratch-ax/live a "arena-x n10"
runset arena-dm2-5-vlive-nowander $V/scratch-adm2/arena-dm2/d5 $V/scratch-adm2/live b "arena-dm2 n5"
runset arena-h5-vlive-nowander $V/scratch-ah/arena-h/d5 $V/scratch-ah/live b "arena-h n5"
echo "$(date -u +%H:%M:%SZ) all three pushed" >> $B/done.txt
