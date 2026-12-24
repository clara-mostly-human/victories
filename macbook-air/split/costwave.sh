#!/bin/zsh
# costwave.sh MAP LINES MOVES SEED...: bin-walkw with the switch off (p), on (q, restart from the root), waves with limit 0.25 and pairs: one of 1,024 (r), two of 512 (s), in turns
setopt NO_BG_NICE; cd /Users/me/Projects/victris/split; M=$1; L=$2; T=$3; shift 3; S=/private/tmp/claude-502/s/540789133633/scratchpad/kc
for s in $@; do for k in p q r s p q r s; do c=1; w=0; case $k in p) c=0;; r) c=0.25; w=1;; s) c=0.25; w=2;; esac
  WAVES=$w SEED=$s MOVES=$S/moves-$M-$s ./bin-walkw $M nets/w128x64.s1.json $L $T 2 1024 $c $S/tape-$M-$L-$s-$k > out/kc/$M-$s-$k.tmp 2>&1; cat out/kc/$M-$s-$k.tmp >> out/kc/$M-$s-$k.txt; done; rm -f $S/tape-$M-$L-$s-[pqrs]; done
