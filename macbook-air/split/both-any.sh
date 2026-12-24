#!/bin/zsh
# both-any.sh: the search with both chips, taking batches in the order they went out against whichever is back first (last number 1), by turns
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; O=$R/out/both; K=$S/ne-kit/neural-engine-beside
W=0/1/2/2048,1/3/4/2048/0,1/3/4/2048/1,1/2/4/2048/0,1/2/4/2048/1,1/4/4/2048/0,1/4/4/2048/1
for r in 1 2; do for m in columns-21 arena-21; do
  echo "== any $m whole round $r $(date +%T) load $(sysctl -n vm.loadavg)"; perl -e 'alarm 90; exec @ARGV' $R/bin-both/trace-any $K/nets $K/models $m whole $W 6 $O/any-$m-$r.csv
done; done > $O/any.txt 2>&1
echo done >> $O/any.txt
