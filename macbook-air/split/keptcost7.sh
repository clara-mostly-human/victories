#!/bin/zsh
# keptcost7.sh MAP LINES MOVES SEED...: as keptcost.sh for bin-walk7 (the better rule for letting stopped lines go), kinds 7 (average of the pair, no limit) and 8 (waiting lines start again, no limit)
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; M=$1; L=$2; T=$3; shift 3; S=/private/tmp/claude-502/s/540789133633/scratchpad/kc; mkdir -p $S out/kc
for s in $@; do while [ ! -s $S/moves-$M-$s ]; do sleep 2; done; for k in 7 8 7 8; do c=1000000; O=pair; [ $k = 8 ] && O=again
  ONLY=$O SEED=$s MOVES=$S/moves-$M-$s ./bin-walk7 $M nets/w128x64.s1.json $L $T 2 1024 $c $S/tape-$M-$L-$s-$k > out/kc/$M-$s-$k.tmp 2>&1; cat out/kc/$M-$s-$k.tmp >> out/kc/$M-$s-$k.txt; done; rm -f $S/tape-$M-$L-$s-[78]; done
