#!/bin/sh
# vkat2.sh: every 5th generation of arena-t2 (from 5), two scoring sets of 100 pairs on seeds 900000 at
# 3,200 lines both sides, ARENA_CLOCK 20, 1 thread each, one after the other, replays kept:
#   vk<g>:  the plain live playbook on the run's net v the same playbook on the live nets (as vka0.sh,
#           same scratch-roam/bin arena)
#   vt<g>:  the same A v taker.json at 3,200 (scratch-fm/bin arena, which has the roam switches)
# Then the replays (gz) and summaries are pushed to field-marshal/data-nets/scratch-b/arena-t2-<g>-vlive/
# and arena-t2-<g>-vtaker/. One line a score in arena-t/vk.txt. Stops on STOPVK.
C=/Volumes/Projects/victris/data/az/scratch-at2; D=$C/arena-t2; LIVE=$C/live
ARENA=/Volumes/Projects/victris/data/az/scratch-roam/bin/arena; ARENA_T=/Volumes/Projects/victris/data/az/scratch-fm/bin/arena
TPL=$C/tpl.json; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
g=5
while [ ! -e $C/STOPVK ]; do
  if [ -s $D/d$g/arena-21.json ]; then
    for k in vk vt; do
      X=$D/$k$g; mkdir -p $X/replays
      sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
      if [ $k = vk ]; then
        sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json; A=$ARENA; what="v K"; dir=vlive
      else
        sed "s/@LINES@/3200/; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $C/taker.json > $X/b.json; A=$ARENA_T; what="v taker"; dir=vtaker
      fi
      while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
      t0=$(date +%s)
      env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed 900000 --threads 1 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
      echo "n$g $what at 3200, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt | cut -c1-90)" >> $D/vk.txt
      Q=$W/$P/arena-t2-$g-$dir; mkdir -p $Q
      for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
      cp $X/eval.txt $Q/summary.txt; cp $X/a.json $Q/a.json; cp $X/b.json $Q/b.json
      ( cd $W && git add $P/arena-t2-$g-$dir && git commit -q -m "arena-t2 n$g $what at 3,200 lines: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
        echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-t2-$g-$dir" >> $C/pushc.log )
    done
    g=$((g+5))
  else
    sleep 120
  fi
done
