#!/bin/zsh
# the merged head (8 steps a wave, a queue on the GPU): a small try first, then its speed with 32, 96 and 256 SIMD groups at the queue
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
until grep -q "^done" out/choices03.log; do sleep 1; done
echo "victris-a2: speed of the search in waves with a queue on the GPU, until about 11:08" > gpu-in-use
echo "begun $(date +%T)" > out/speed3.txt
perl -e 'alarm 12; exec @ARGV' metal-check/choices-q arena-21 one-col/arena-21.json 1 0,117 100000 q-try:gpuwaves:4096:0.25:32:1:64:4:1 2>&1 | grep "TOLD\|wave\|panick" | cut -c1-260 >> out/speed3.txt
if [ $(grep -c "^TOLD" out/speed3.txt) -eq 2 ]; then
  for v in 96 32 256; do
    echo "## $v splits, $(date +%T)" >> out/speed3.txt
    GPUSEARCH_SPLITS=$v perl -e 'alarm 45; exec @ARGV' metal-check/wavespeed-q $N 450 50 1000000 4 w4096a2,w8192a2 2>&1 | grep -v "^gpu" >> out/speed3.txt
  done
fi
mv gpu-in-use out/gpu-in-use.last
echo "done $(date +%T)" >> out/speed3.txt
