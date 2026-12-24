#!/bin/zsh
# the four ways (GPU alone, with the core, with the Neural Engine, all three), several 1 and 2, waves of 4,096 and 8,192, two rounds by turns; stops for whoever puts up race/gpu-long-run
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4; o=out/four199; mkdir -p $o; A=$PWD/models/ane
M=$A/arena-21.whole.v512.mlmodelc,$A/columns-21.whole.v512.mlmodelc,$A/pillars-21.whole.v512.mlmodelc
slot() { while [ -e ../race/gpu-long-run ] || { [ -e gpu-in-use ] && ! grep -q "^split thread" gpu-in-use }; do [ -e gpu-in-use ] && grep -q "^split thread" gpu-in-use && mv gpu-in-use out/gpu-in-use.last; sleep 1; done; echo "split thread (GPU, Neural Engine and core by turns), until about $1" > gpu-in-use }
r() { slot $END; echo "from $(date +%T)" > $o/$1.txt; WAVES_ONLY=moves WAVES_SET=several=$2 perl -e 'alarm 58; exec @ARGV' metal-check/waves-199 $N 450 60 4 4096,8192 >> $o/$1.txt 2> $o/$1.err; echo "ended $? $(date +%T)" >> $o/$1.txt; }
END=${1:-12:33}
for k in 1 2; do for s in 1 2; do
  r gpu-s$s-$k $s
  GPUSEARCH_NINE=core r core-s$s-$k $s
  GPUSEARCH_NINE=$M GPUSEARCH_NINE_HOW=2:8:16:16384:0 r nine-s$s-$k $s
  GPUSEARCH_NINE=$M GPUSEARCH_NINE_HOW=2:8:16:16384:64 r all-s$s-$k $s
done; done
mv gpu-in-use out/gpu-in-use.last; echo "done $(date +%T)" > $o/done.txt
