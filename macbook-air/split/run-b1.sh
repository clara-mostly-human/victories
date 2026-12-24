#!/bin/zsh
# the version with a step for each level: steps, new lines beside the 40-step version by turns, then the Neural Engine with and without the next best turn
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; o=out/b1; mkdir -p $o
until [ ! -e gpu-in-use ] && [ ! -e ../race/gpu-long-run ]; do sleep 1; done
echo "split thread (live search timings), until about ${1:-11:20}" > gpu-in-use
export ANE=$PWD/models/ane; r() { local f=$1; shift; date +%T > $o/$f.txt; perl -e 'alarm 50; exec @ARGV' "$@" >> $o/$f.txt 2> $o/$f.err; date +%T >> $o/$f.txt; }
r time4096 metal-check/wavetime-b1 $N 4096 20
r time8192 metal-check/wavetime-b1 $N 8192 20
for k in 1 2; do
  r b1-$k metal-check/wavespeed-b1 $N 450 50 700000 2 w4096a2,w8192a2
  r l12-$k metal-check/wavespeed-l12 $N 450 50 700000 2 w4096a2,w8192a2
done
for k in 1 2; do for t in 0 1 2; do GPUSEARCH_OTHER=$t r other$t-$k metal-check/wavespeed-b1 $N 450 50 700000 2 w4096a2,n4096a2h2:8:16:16384; done; done
mv gpu-in-use out/gpu-in-use.last; echo "all done $(date +%T)" > $o/done.txt
