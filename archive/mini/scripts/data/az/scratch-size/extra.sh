#!/bin/sh
# extra.sh (coordinator 01:35Z): w128 v live at 3,200 lines, untimed, beside gate 8 and the loops at loop
# niceness, 1 thread each, both at once: (a) drawn openings on seeds 901000; (b) fixed openings (wander keys
# removed) on seeds 900000. Pushed as size-w128-3200-901000/ and size-w128-3200-nowander/.
V=/Volumes/Projects/victris/data/az; S=$V/scratch-size; TPL=$V/scratch-adm2/tpl.json; A=$V/scratch-fm/bin/arena
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
oneset() { NAME=$1; SEED=$2; FIXED=$3; X=$S/$NAME; mkdir -p $X/replays
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/w128\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json
  if [ "$FIXED" = 1 ]; then for k in a b; do python3 -c "
import json; d=json.load(open('$X/$k.json')); [d.pop(x,None) for x in ('tree_pv_wander','tree_pv_wander_seed','tree_pv_roam')]; json.dump(d,open('$X/$k.json','w'))"; done; fi
  echo "$(date -u +%H:%M:%SZ) $NAME started" >> $S/size.log
  env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed $SEED --threads 1 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  ls $X/replays/*.jsonl > $X/list.txt; python3 $S/margin.py $X/list.txt > $X/margin.txt; python3 $V/scratch-ax/chunks.py $X/replays $SEED > $X/chunks.txt
  echo "$(date -u +%H:%M:%SZ) $NAME done: $(sed -n 1p $X/eval.txt) | $(cat $X/margin.txt)" >> $S/size.log
  Q=$W/$P/size-$NAME; mkdir -p $Q; for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/margin.txt $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/size-$NAME && git commit -q -m "size test $NAME: w128 v live at 3,200 lines, seeds $SEED, $([ "$FIXED" = 1 ] && echo fixed || echo drawn) openings: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): size-$NAME" >> $S/pushc.log ); }
oneset w128-3200-901000 901000 0 & sleep 45; oneset w128-3200-nowander 900000 1; wait
echo "$(date -u +%H:%M:%SZ) both extra w128 sets pushed" >> $S/size.log
