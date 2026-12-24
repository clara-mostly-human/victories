#!/bin/zsh
# keptcost5.sh MAP LINES MOVES SEED...: as keptcost.sh for bin-walk5 (the better rule for letting stopped lines go), kinds 5 (limit 1) and 6 (no limit: cap very large)
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; M=$1; L=$2; T=$3; shift 3; S=/private/tmp/claude-502/s/540789133633/scratchpad/kc; mkdir -p $S out/kc
for s in $@; do while [ ! -s $S/moves-$M-$s ]; do sleep 2; done; for k in 5 6 5 6; do c=1; [ $k = 6 ] && c=1000000
  SEED=$s MOVES=$S/moves-$M-$s ./bin-walk5 $M nets/w128x64.s1.json $L $T 2 1024 $c $S/tape-$M-$L-$s-$k > out/kc/$M-$s-$k.tmp 2>&1; cat out/kc/$M-$s-$k.tmp >> out/kc/$M-$s-$k.txt; done; rm -f $S/tape-$M-$L-$s-[56]; done
