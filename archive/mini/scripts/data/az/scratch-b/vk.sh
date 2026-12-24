#!/bin/sh
# vk.sh: every STEP-th generation of columns-b and pillars-b (STEP=5 unless given), the run's
# scoring playbook d<g>/e.json (learner playbook: live playbook + corner and wall shots, fog
# ticks 10, opening draw) against the same playbook on the LIVE nets ("K"), 200 games on
# seeds 900000, 1 thread. One line a score in <run>/vk.txt. Stops on STOPVK.
B=/Volumes/Projects/victris/data/az/scratch-b; LIVE=/Volumes/Projects/victris/data/az/scratch/live
ARENA=/Volumes/Projects/victris/data/az/scratch-roam/bin/arena
STEP=${STEP:-5}; gc=${1:-50}; gp=${2:-50}
while [ ! -e $B/STOPVK ]; do
  did=0
  for pair in columns-b:columns-21:gc pillars-b:pillars-21:gp; do
    run=${pair%%:*}; rest=${pair#*:}; map=${rest%%:*}; var=${rest#*:}
    eval g=\$$var; D=$B/$run
    [ -s $D/d$g/e.json ] && [ -s $D/eval$g.txt ] || continue
    W=$D/vk$g; mkdir -p $W
    cp $D/d$g/e.json $W/a.json
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$LIVE\"|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $D/d$g/e.json > $W/b.json
    while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
    t0=$(date +%s)
    env ARENA_MAPS=$map ARENA_CLOCK=20 nice -n 15 $ARENA --pairs 100 --seed 900000 --threads 1 --a $W/a.json --b $W/b.json > $W/eval.txt 2>&1 < /dev/null
    echo "n$g v K, $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s: $(sed -n 1p $W/eval.txt | cut -c1-90)" >> $D/vk.txt
    eval $var=$((g+STEP)); did=1
  done
  [ $did -eq 1 ] || sleep 60
done
