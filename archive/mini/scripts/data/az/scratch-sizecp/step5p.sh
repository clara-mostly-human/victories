#!/bin/sh
V=/Volumes/Projects/victris/data/az; S=$V/scratch-sizecp; TPL=$V/scratch-adm2/tpl.json; B=$V/scratch-fm/bin; m=pillars-21; T=3
W=/Volumes/Projects/victris-fog; P=field-marshal/data-nets/scratch-b; Q=$W/$P/size-$m
for k in W C; do
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/$m/$k\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $S/$m/$k-3200.a.json
  sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$S/$m/live\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $S/$m/$k-3200.b.json
  env ARENA_MAPS=$m ARENA_CLOCK=20 nice -n 15 $B/arena --pairs 100 --seed 900000 --threads $T --a $S/$m/$k-3200.a.json --b $S/$m/$k-3200.b.json > $S/$m/$k-3200.txt 2>&1 < /dev/null
  echo "$(date -u +%H:%M:%SZ) $m $k-3200: $(sed -n 1p $S/$m/$k-3200.txt)" >> $S/run.log; cp $S/$m/$k-3200.txt $Q/$k-3200-summary.txt
done
( cd $W && git add $P/size-$m && git commit -q -m "size test on $m: W and C v live at 3,200 lines

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" && for i in 1 2 3 4; do git push -q origin claude/project-thread-p5v4la && break; sleep $((i*4)); done
  echo "$(date -u +%H:%M:%SZ) $(git rev-parse --short HEAD): size-$m 3,200-line scores pushed" >> $S/run.log )
for p in $(cat $S/um-pids.txt); do kill -CONT $p; done; echo "$(date -u +%H:%M:%SZ) resumed (pillars step 5 done)" >> $V/scratch-aum/start.log
echo "$(date -u +%H:%M:%SZ) pillars step 5 done; arena-um resumed" >> $S/run.log
