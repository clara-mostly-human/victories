#!/bin/zsh
# mix1.sh: columns 512x256 from three groups of teachers in nearly equal parts: sp4 (night-exact and repaired), sp5 (steps-plain), sp7 (new-plain); sp6 stays unseen. Then as flat as columns-steps-plain
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/s2; S=kit/nets-13/columns-steps-plain.json; D=$C/sp4,$C/sp5,$C/sp7
while pgrep -f src/small2.sh > /dev/null; do sleep 1; done
r() { echo "== s2/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/s2/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r mix-steps $S $D $XC 40000 0.0005
r mix-a data/r6/col-a.json $D $XC 40000 0.0005
for n in mix-steps mix-a; do $PY src/flat.py data/s2/$n.json $S data/s2/$n-flat.json $C/sp5,$C/sp7; done
for g in sp4 sp5 sp6 sp7; do echo "-- $g"; GPU=1 $PY src/ens.py $C/$g/test.bin $S data/mix-col/new.json data/r6/col-a.json data/s1/col-half.json data/s2/mix-steps.json data/s2/mix-steps-flat.json data/s2/mix-a.json data/s2/mix-a-flat.json; done
$PY src/score.py data/val/games7 $S data/mix-col/new.json data/r6/col-a.json | grep -v "ticks\|before\|earlier"
date +%T
