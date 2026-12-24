#!/bin/zsh
# costpair.sh MAP LINES MOVES SEED...: bin-walk9 with the switch off (a), on with a restart from the root (b), on with one from the last position (c), in turns
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; M=$1; L=$2; T=$3; shift 3; S=/private/tmp/claude-502/s/540789133633/scratchpad/kc
for s in $@; do for k in a b c a b c a b c; do c=1; O=; [ $k = a ] && c=0; [ $k = c ] && O=near
  ONLY=$O SEED=$s MOVES=$S/moves-$M-$s ./bin-walk9 $M nets/w128x64.s1.json $L $T 1 1024 $c $S/tape-$M-$L-$s-$k > out/kc/$M-$s-$k.tmp 2>&1; cat out/kc/$M-$s-$k.tmp >> out/kc/$M-$s-$k.txt; done; rm -f $S/tape-$M-$L-$s-[abc]; done
