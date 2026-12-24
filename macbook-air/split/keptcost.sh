#!/bin/zsh
# keptcost.sh MAP LINES MOVES SEED...: what the switch costs a line, the same moves played with it off and on, the tree kept
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; M=$1; L=$2; T=$3; shift 3; S=/private/tmp/claude-502/s/540789133633/scratchpad/kc; mkdir -p $S out/kc
for s in $@; do for c in 0 1 0 1; do
  SEED=$s MOVES=$S/moves-$M-$s ./bin-walk4 $M nets/w128x64.s1.json $L $T 2 1024 $c $S/tape-$M-$L-$s-$c > out/kc/$M-$s-$c.tmp 2>&1; cat out/kc/$M-$s-$c.tmp >> out/kc/$M-$s-$c.txt; done; rm -f $S/tape-$M-$L-$s-*; done
