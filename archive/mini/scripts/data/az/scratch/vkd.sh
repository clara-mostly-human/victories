#!/bin/sh
# vkd.sh RUNDIR NAME TEMPLATE GENS: drawn openings only (coordinator 19 Dec 00:57Z, size-test loops); otherwise as vk2.sh. For each generation g in GENS
# (e.g. "10" or "5 10"), once RUNDIR/NAME/d<g>/arena-21.json exists: the run's net v live at 3,200 lines,
# seeds 900000, 100 pairs each way, both sets at once on 1 thread each, ARENA_CLOCK 20, no setup:
#   (a) drawn openings: RUNDIR/tpl.json books (wander 1e-06, seed 1 A / 2 B)  -> scratch-b/<TEMPLATE>-vlive/
#   (b) fixed openings: the same books without tree_pv_wander, _seed, tree_pv_roam -> <TEMPLATE>-vlive-nowander/
# TEMPLATE has @G@ for the generation (arena-dm2-@G@, arena-dxm@G@, arena-x@G@). Log RUNDIR/pushc.log and
# RUNDIR/NAME/vk.txt. Stops on RUNDIR/STOPVKD.
C=$1; R=$2; T=$3; GENS=$4; D=$C/$R; LIVE=$C/live; TPL=$C/tpl.json
V=/Volumes/Projects/victris/data/az; A=$V/scratch-fm/bin/arena; W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b
oneset() { g=$1; m=$2; N=$(echo $T | sed "s/@G@/$g/"); sfx=""; [ $m = b ] && sfx=-nowander
  X=$D/vk$g-$m; mkdir -p $X/replays
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $X/a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $X/b.json
  if [ $m = b ]; then for k in a b; do python3 -c "
import json; d=json.load(open('$X/$k.json')); [d.pop(x,None) for x in ('tree_pv_wander','tree_pv_wander_seed','tree_pv_roam')]; json.dump(d,open('$X/$k.json','w'))"; done; fi
  t0=$(date +%s)
  env ARENA_MAPS=arena-21 ARENA_CLOCK=20 ARENA_REPLAYS=$X/replays nice -n 15 $A --pairs 100 --seed 900000 --threads 1 --a $X/a.json --b $X/b.json > $X/eval.txt 2>&1 < /dev/null
  echo "n$g v live at 3200 ($m: $([ $m = a ] && echo drawn || echo fixed) openings), $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $X/eval.txt | cut -c1-90)" >> $D/vk.txt
  python3 $V/scratch-ax/chunks.py $X/replays 900000 > $X/chunks.txt
  Q=$W/$P/$N-vlive$sfx; mkdir -p $Q
  for f in $X/replays/*; do gzip -c $f > $Q/$(basename $f).gz; done
  cp $X/eval.txt $Q/summary.txt; cp $X/chunks.txt $X/a.json $X/b.json $Q/
  ( cd $W && git add $P/$N-vlive$sfx && git commit -q -m "$R n$g v live at 3,200 lines, seeds 900000, $([ $m = a ] && echo drawn || echo fixed) openings: replays and summary ($(sed -n 1p $X/eval.txt | sed 's/ (95%.*//'))

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
    echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): $N-vlive$sfx" >> $C/pushc.log ); }
for g in $GENS; do
  until [ -e $C/STOPVKD ] || [ -s $D/d$g/arena-21.json ]; do sleep 60; done
  [ -e $C/STOPVKD ] && exit 0
  while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
  oneset $g a
done
