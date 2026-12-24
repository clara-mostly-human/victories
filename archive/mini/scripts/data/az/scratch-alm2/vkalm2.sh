#!/bin/sh
# vkalm2.sh: arena-lm2's n5 and n10, three scoring sets of 100 pairs on seeds 900000 at 3,200 lines both
# sides, ARENA_CLOCK 20, 1 thread each, one after the other, replays kept, as arena-t was scored:
#   vk:  plain live playbook (tpl.json) on the run's net v the same on the live nets (scratch-roam/bin arena)
#   vt:  same A v taker.json (health) at 3,200, wander seed 2 (scratch-fm/bin arena)
#   vtb: same A v takerb.json (both pads) at 3,200, wander seed 2 (scratch-fm/bin arena)
# Pushed (gz replays, summary, books) to field-marshal/data-nets/scratch-b/arena-lm2-<g>-vlive/, -vtaker/, -vtakerb/.
C=/Volumes/Projects/victris/data/az/scratch-alm2; D=$C/arena-lm2; LIVE=$C/live
ARENA=/Volumes/Projects/victris/data/az/scratch-roam/bin/arena; ARENA_T=/Volumes/Projects/victris/data/az/scratch-fm/bin/arena
TPL=$C/tpl.json; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
g=5
while [ ! -e $C/STOPVK ] && [ $g -le 10 ]; do
  if [ -s $D/d$g/arena-21.json ]; then
    for k in vk vt vtb; do
      X=$D/$k$g; mkdir -p $X/replays
      sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
      case $k in
        vk) sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json; A=$ARENA; what="v K"; dir=vlive ;;
        vt) sed "s/@LINES@/3200/; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $C/taker.json > $X/b.json; A=$ARENA_T; what="v taker"; dir=vtaker ;;
        vtb) sed "s/@LINES@/3200/; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $C/takerb.json > $X/b.json; A=$ARENA_T; what="v takerb"; dir=vtakerb ;;
      esac
      while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
      t0=$(date +%s)
      env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed 900000 --threads 1 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
      echo "n$g $what at 3200, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt | cut -c1-90)" >> $D/vk.txt
      Q=$W/$P/arena-lm2-$g-$dir; mkdir -p $Q
      for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
      cp $X/eval.txt $Q/summary.txt; cp $X/a.json $Q/a.json; cp $X/b.json $Q/b.json
      ( cd $W && git add $P/arena-lm2-$g-$dir && git commit -q -m "arena-lm2 n$g $what at 3,200 lines: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
        echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-lm2-$g-$dir" >> $C/pushc.log )
    done
    g=$((g+5))
  else
    sleep 120
  fi
done
