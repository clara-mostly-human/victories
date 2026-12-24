#!/bin/sh
# vsf.sh RUN_DIR MAP FROZEN_GEN FIRST_G: from FIRST_G on, every 5th generation of the run also
# plays its own frozen generation FROZEN_GEN (waited for and copied when it appears), 200 games
# on seeds 900000, both sides on the learner's scoring playbook (opening draw, wander
# 0.000001, own seed each). One line a generation in RUN_DIR/vsfrozen.txt. Stops on STOPVF.
H=/Volumes/Projects/victris/data/az/scratch-roam
D=$1; map=$2; fz=$3; g=$4
F=$D/frozen/f$fz
while [ ! -s $D/n$fz.json ]; do sleep 60; done
mkdir -p $F && [ -s $F/$map.json ] || cp $D/n$fz.json $F/$map.json
while [ ! -e $H/STOPVF ]; do
  if [ -s $D/d$g/e.json ] && [ -s $D/eval$g.txt ]; then
    W=$D/vf$g; mkdir -p $W
    cp $D/d$g/e.json $W/a.json
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$F\"|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $D/d$g/e.json > $W/b.json
    while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
    env ARENA_MAPS=$map ARENA_CLOCK=20 nice -n 15 $H/bin/arena --pairs 100 --seed 900000 --threads 2 --a $W/a.json --b $W/b.json > $W/eval.txt 2>&1 < /dev/null
    echo "n$g v nF(n$fz), $(date -u +%Y-%m-%dT%H:%M:%SZ): $(sed -n 1p $W/eval.txt | cut -c1-90)" >> $D/vsfrozen.txt
    g=$((g+5))
  else
    sleep 120
  fi
done
