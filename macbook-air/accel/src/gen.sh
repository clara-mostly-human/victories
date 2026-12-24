#!/bin/zsh
# gen.sh MAP OUT START BATCHES RATE "DIR,DIR" FILES...: one generation of the isolation self-play. FILES (AZG3) are laid out into the first DIR
# (the others are earlier generations' folders, taught along), START is new:MAP:512x256 for the first generation, else the last one's network.
# From blank, 40,000 batches at 0.002 (tried Dec 22 on 701,125 converted positions: 0.0005 to 0.004). The GPU by src/slot.sh.
cd /Users/me/Projects/victris/accel; m=$1 o=$2 s=$3 n=$4 r=$5 d=$6; shift 6
source <(sed -n '/^cd /p;/^export/p' src/next2.sh); mkdir -p $(dirname $o)
echo "== check $(date +%T)"; nice -n 5 target/release/netbench own-check $m $@
echo "== lay out $(date +%T)"; nice -n 5 target/release/netbench own-spread $m ${d%%,*} 8 4 $@ || exit 1
echo "== teach $(date +%T)"; src/slot.sh $((n / 1000 + 10)) nice -n 3 $PY src/mlx_tune2.py $s $o $d data/exact/none 0 $n $r 1 | grep -v "exact answers"; date +%T
