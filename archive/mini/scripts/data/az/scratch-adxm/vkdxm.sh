#!/bin/sh
# vkdxm.sh: arena-dxm's n5 and n10 v live: the plain live playbook (tpl.json) on the run's net v the same
# on the live nets, 3,200 lines both sides, 100 pairs on seeds 900000 and 100 pairs on 901000 (both sets
# at once, 1 thread each), ARENA_CLOCK 20, no setup; replays (gz) + summary pushed per set to
# field-marshal/data-nets/scratch-b/arena-dxm<g>-vlive/ and arena-dxm<g>-vlive-901000/.
C=/Volumes/Projects/victris/data/az/scratch-adxm; D=$C/arena-dxm; LIVE=$C/live; A=/Volumes/Projects/victris/data/az/scratch-fm/bin/arena
TPL=$C/tpl.json; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
oneset() { g=$1; s=$2; sfx=$3
  X=$D/vk$g$sfx; mkdir -p $X/replays
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json
  t0=$(date +%s)
  env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed $s --threads 1 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  echo "n$g v live at 3200 seeds $s, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt | cut -c1-90)" >> $D/vk.txt
  python3 /Volumes/Projects/victris/data/az/scratch-ax/chunks.py $X/replays $s > $X/chunks.txt
  Q=$W/$P/arena-dxm$g-vlive$sfx; mkdir -p $Q
  for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/arena-dxm$g-vlive$sfx && git commit -q -m "arena-dxm n$g v live at 3,200 lines on seeds $s: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): arena-dxm$g-vlive$sfx" >> $C/pushc.log ); }
g=5
while [ ! -e $C/STOPVK ] && [ $g -le 10 ]; do
  if [ -s $D/d$g/arena-21.json ]; then
    while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
    oneset $g 900000 "" & sleep 60; oneset $g 901000 -901000; wait
    g=$((g+5))
  else
    sleep 120
  fi
done
