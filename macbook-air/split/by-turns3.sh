#!/bin/zsh
# by-turns3.sh PID: when that has ended, hand-overs 0 and 12 by turns where searches share the GPU: 3, 2, and 2 with 3 batches out each
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; W=2k0w2048n512t8h128
while kill -0 $1 2>/dev/null; do sleep 2; done
for i in 1 2 3; do
SEVERAL_CASES="
$W $W $W
$W $W -
3w1024 3w1024 -
$W - -
" SEVERAL_BUILT=1 SPEED=$R/bin-speed-31ec SEVERAL_LEAD=30 bash $S/several/run.sh $S/at-31ec/field-marshal $S/kit4/x/gpu-search-kit4 $R/out/turn3-$i 8 600000
done
echo done > $R/out/turn3-done.txt
