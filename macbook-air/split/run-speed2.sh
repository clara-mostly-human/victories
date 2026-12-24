#!/bin/zsh
# 12 levels, 24 levels, 24 with only those handed over that are needed: speed on the big networks, one after another and back again
cd /Users/me/Projects/victris/split; N=/private/tmp/claude-502/s/540789133633/scratchpad/kit4/x/gpu-search-kit4
until grep -q "^done" out/choices03.log; do sleep 2; done
while [ -e ../race/gpu-long-run ]; do sleep 2; done
echo "victris-a2: speed of the search in waves with more levels, until $(date -v+100S +%T)" > gpu-in-use
echo "begun $(date +%T)" > out/speed2.txt
for v in l12 l24 a24 a24 l24 l12; do
  echo "## $v" >> out/speed2.txt
  perl -e 'alarm 40; exec @ARGV' metal-check/wavespeed-$v $N 450 50 1000000 4 w4096a2 2>/dev/null >> out/speed2.txt
done
mv gpu-in-use out/gpu-in-use.last
echo "done $(date +%T)" >> out/speed2.txt
