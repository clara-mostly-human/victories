#!/bin/zsh
# the choices with and without `other`, GPU alone, on the 50 positions of the judge, in pieces
cd /Users/me/Projects/victris/split
until [ ! -e gpu-in-use ] && [ ! -e ../race/gpu-long-run ]; do sleep 1; done
echo "split thread (choices of the live search), until about 11:25" > gpu-in-use
for ps in 0-24 100-124; do for o in 0 2; do
  GPUSEARCH_OTHER=$o perl -e 'alarm 58; exec @ARGV' metal-check/choices-b1 arena-21 one-col/arena-21.json 1 $ps 655000 n4096-o$o:gpuwaves:4096:0.25:32:1:64:4:1 n8192-o$o:gpuwaves:8192:0.25:32:1:64:4:1 > out/choices04-$o-$ps.txt 2>> out/choices04.err
done; done
mv gpu-in-use out/gpu-in-use.last; echo "done $(date +%T)" > out/choices04.log
