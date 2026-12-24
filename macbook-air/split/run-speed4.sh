#!/bin/zsh
# where a wave's time goes: old (40 steps) and new (queue) with different numbers of SIMD groups; then the step check; then both speeds at the same moment
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
until grep -q "^done" out/speed3.txt; do sleep 0.5; done
echo "victris-a2: where a wave's time goes, until about 11:08" > gpu-in-use
echo "begun $(date +%T)" > out/speed4.txt
echo "## 40 steps" >> out/speed4.txt; perl -e 'alarm 15; exec @ARGV' metal-check/wavetime-l12 $N 4096 40 2>/dev/null >> out/speed4.txt
for v in 4 8 16 32 64 128; do echo "## queue, $v" >> out/speed4.txt; GPUSEARCH_SPLITS=$v perl -e 'alarm 15; exec @ARGV' metal-check/wavetime-q $N 4096 40 2>/dev/null >> out/speed4.txt; done
echo "## step check $(date +%T)" >> out/speed4.txt
STEPS_SAFE=1 perl -e 'alarm 25; exec @ARGV' metal-check/steps-q 6000 2 1024 >> out/speed4.txt 2>&1
echo "## speeds $(date +%T)" >> out/speed4.txt
perl -e 'alarm 25; exec @ARGV' metal-check/wavespeed-l12 $N 450 50 1000000 3 w4096a2 2>/dev/null | grep mean >> out/speed4.txt
for v in 8 16; do GPUSEARCH_SPLITS=$v perl -e 'alarm 25; exec @ARGV' metal-check/wavespeed-q $N 450 50 1000000 3 w4096a2 2>/dev/null | sed "s/^/$v /" | grep mean >> out/speed4.txt; done
mv gpu-in-use out/gpu-in-use.last
echo "done $(date +%T)" >> out/speed4.txt
