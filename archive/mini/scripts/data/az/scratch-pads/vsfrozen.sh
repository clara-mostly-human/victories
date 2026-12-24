#!/bin/sh
# vsfrozen.sh: columns-21 from n50 on, every 5th generation also plays nF (n45, frozen just
# before live joined the lesson games as a pad-taking opponent), 200 games on seeds 900000,
# both sides on the learner's scoring playbook (opening draw, wander 0.000001, own seed each).
# One line a generation in columns-21/vsfrozen.txt. Runs until STOPVF exists.
H=${VH:-/Volumes/Projects/victris/data/az/scratch}
D=${VD:-$H/columns-21}
F=$D/frozen/f
mkdir -p $F && cp $D/frozen/nF-n45.json $F/columns-21.json
g=${VG:-50}
while [ ! -e $H/STOPVF ]; do
  if [ -s $D/d$g/e.json ] && [ -s $D/eval$g.txt ]; then
    W=$D/vf$g; mkdir -p $W
    cp $D/d$g/e.json $W/a.json
    sed "s|\"tree_pv_dir\": \"[^\"]*\"|\"tree_pv_dir\": \"$F\"|; s|\"tree_pv_wander_seed\": 1|\"tree_pv_wander_seed\": 2|" $D/d$g/e.json > $W/b.json
    while [ -e $H/../../run/batch.pause ]; do sleep 30; done
    env ARENA_MAPS=columns-21 ARENA_CLOCK=20 nice -n 15 $H/bin/arena --pairs 100 --seed 900000 --threads 2 --a $W/a.json --b $W/b.json > $W/eval.txt 2>&1 < /dev/null
    echo "n$g v nF(n45), $(date -u +%Y-%m-%dT%H:%M:%SZ): $(sed -n 1p $W/eval.txt | cut -c1-90)" >> $D/vsfrozen.txt
    g=$((g+5))
  else
    sleep 120
  fi
done
