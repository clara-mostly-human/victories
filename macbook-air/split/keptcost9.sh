#!/bin/zsh
# keptcost9.sh MAP LINES MOVES SEED...: as keptcost.sh for bin-walk9 (the better rule for letting stopped lines go), kind 9 (all three, but a line that waited chooses again from its last position)
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; M=$1; L=$2; T=$3; shift 3; S=/private/tmp/claude-502/s/540789133633/scratchpad/kc; mkdir -p $S out/kc
for s in $@; do while [ ! -s $S/moves-$M-$s ]; do sleep 2; done; for k in 9 9; do c=1; O=near
  ONLY=$O SEED=$s MOVES=$S/moves-$M-$s ./bin-walk9 $M nets/w128x64.s1.json $L $T 2 1024 $c $S/tape-$M-$L-$s-$k > out/kc/$M-$s-$k.tmp 2>&1; cat out/kc/$M-$s-$k.tmp >> out/kc/$M-$s-$k.txt; done; rm -f $S/tape-$M-$L-$s-9; done
