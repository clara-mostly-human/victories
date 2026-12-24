#!/bin/sh
# vksm.sh: arena-sm's n5 and n10, two scoring sets of 100 pairs on seeds 900000 at 3,200 lines both
# sides, ARENA_CLOCK 20, 1 thread each, one after the other, replays kept (scratch-asm/bin arena,
# which has tree_pv_snipe and ARENA_SNIPELOG; the dash-shot hits go to snipe.log beside eval.txt):
#   vk<g>: the plain live playbook (tpl.json) on the run's net v the same on the live nets
#   vs<g>: the same A v snipe.json at 3,200 (wander seed 2)
# Pushed (gz replays, summary, snipe.log, books) to field-marshal/data-nets/scratch-b/arena-sm<g>-vlive/
# and arena-sm<g>-vsnipe/. One line a score in arena-sm/vk.txt. Stops on STOPVK or after n10.
C=/Volumes/Projects/victris/data/az/scratch-asm; D=$C/arena-sm; LIVE=$C/live; A=$C/bin/arena
TPL=$C/tpl.json; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
g=5
while [ ! -e $C/STOPVK ] && [ $g -le 10 ]; do
  if [ -s $D/d$g/arena-21.json ]; then
    for k in vk vs; do
      X=$D/$k$g; mkdir -p $X/replays
      sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
      if [ $k = vk ]; then
        sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json; what="v live"; dir=vlive
      else
        sed "s/@LINES@/3200/; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $C/snipe.json > $X/b.json; what="v snipe"; dir=vsnipe
      fi
      while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
      t0=$(date +%s)
      env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_SNIPELOG=1 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed 900000 --threads 1 --a $X/a.json --b $X/b.json > $X/eval.txt 2> $X/snipe.log < /dev/null
      echo "n$g $what at 3200, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt | cut -c1-90)" >> $D/vk.txt
      python3 $C/dashshots.py $X/replays $X/snipe.log >> $D/vk.txt
      Q=$W/$P/arena-sm$g-$dir; mkdir -p $Q
      for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
      cp $X/eval.txt $Q/summary.txt; cp $X/snipe.log $Q/snipe.log; cp $X/a.json $Q/a.json; cp $X/b.json $Q/b.json
      ( cd $W && git add $P/arena-sm$g-$dir && git commit -q -m "arena-sm n$g $what at 3,200 lines: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
        echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-sm$g-$dir" >> $C/pushc.log )
    done
    g=$((g+5))
  else
    sleep 120
  fi
done
