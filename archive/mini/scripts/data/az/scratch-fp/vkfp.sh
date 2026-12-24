#!/bin/sh
# vkah.sh: every 5th (from 5) generation of arena-fp, the plain live playbook on the run's net v the
# same playbook on the LIVE nets ("K"), BOTH sides at 3,200 lines (tree_iters 3200), 100 pairs on
# seeds 900000, ARENA_CLOCK 20, 1 thread. Playbooks built from columns-b's scoring playbook
# (the run itself scores nothing). One line a score in arena-fp/vk.txt. Stops on STOPVK.
C=/Volumes/Projects/victris/data/az/scratch-fp; D=$C/arena-fp; LIVE=/Volumes/Projects/victris/data/az/scratch-fp/live
ARENA=/Volumes/Projects/victris/data/az/scratch-roam/bin/arena
TPL=/Volumes/Projects/victris/data/az/scratch-fp/tpl.json  # the live playbook (no shot switches) at 800 lines, frozen from columns-b d257/e.json
g=5
while [ ! -e $C/STOPVK ]; do
  if [ -s $D/d$g/arena-21.json ]; then
    W=$D/vk$g; mkdir -p $W
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $W/a.json
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $W/b.json
    while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
    t0=$(date +%s)
    env ARENA_MAPS=arena-21 ARENA_CLOCK=20 nice -n 15 $ARENA --pairs 100 --seed 900000 --threads 1 --a $W/a.json --b $W/b.json > $W/eval.txt 2>&1 < /dev/null
    echo "n$g v K at 3200, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $W/eval.txt | cut -c1-90)" >> $D/vk.txt
    g=$((g+5))
  else
    sleep 120
  fi
done
