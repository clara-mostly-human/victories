#!/bin/zsh
# both-any.sh: the search with both chips, taking batches in the order they went out against whichever is back first (last number 1), by turns
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; O=$R/out/both; K=$S/ne-kit/neural-engine-beside
W=0/1/2/2048,1/2/4/2048/0/1,1/2/4/2048/1/128,1/2/4/2048/1/256,1/3/4/2048/1/128,1/3/4/2048/1/256,0/1/2/2048/0/256
for r in 1 2; do for m in columns-21 arena-21; do
  echo "== few $m whole round $r $(date +%T) load $(sysctl -n vm.loadavg)"; perl -e 'alarm 90; exec @ARGV' $R/bin-both/trace-few $K/nets $K/models $m whole $W 6 $O/few-$m-$r.csv
done; done > $O/few.txt 2>&1
echo done >> $O/few.txt
