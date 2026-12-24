#!/bin/sh
# vkd.sh: generations 1, 3, 5 and every 5th of pillars-d, the learner playbook on the run's net v the
# same playbook on the LIVE nets ("K"), BOTH sides at 3,200 lines (tree_iters 3200), 100 pairs on
# seeds 900000, ARENA_CLOCK 20, 1 thread. Playbooks built from columns-b's scoring playbook
# (the run itself scores nothing). One line a score in pillars-d/vk.txt. Stops on STOPVK.
C=/Volumes/Projects/victris/data/az/scratch-pd; D=$C/pillars-d; LIVE=/Volumes/Projects/victris/data/az/scratch/live
ARENA=/Volumes/Projects/victris/data/az/scratch-roam/bin/arena
TPL=/Volumes/Projects/victris/data/az/scratch-b/columns-b/d257/e.json  # frozen: the learner playbook (live + fog 10 + corner and wall shots) as vkpc used
g=1
while [ ! -e $C/STOPVK ]; do
  if [ -s $D/d$g/pillars-21.json ]; then
    W=$D/vk$g; mkdir -p $W
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$D/d$g\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|" $TPL > $W/a.json
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_iters\": [0-9]*|\"tree_iters\": 3200|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $TPL > $W/b.json
    while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
    t0=$(date +%s)
    env ARENA_MAPS=pillars-21 ARENA_CLOCK=20 nice -n 15 $ARENA --pairs 100 --seed 900000 --threads 1 --a $W/a.json --b $W/b.json > $W/eval.txt 2>&1 < /dev/null
    echo "n$g v K at 3200, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $W/eval.txt | cut -c1-90)" >> $D/vk.txt
    case $g in 1) g=3 ;; 3) g=5 ;; *) g=$((g+5)) ;; esac
  else
    sleep 120
  fi
done
