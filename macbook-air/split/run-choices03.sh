#!/bin/zsh
# part 2 of gpu-search/waves/03-choices.sh on 5c7124fab, in pieces of about a minute, only while nobody else times on the GPU
cd /Users/me/Projects/victris/split
sets=(n8192-s0.25:gpuwaves:8192:0.25:32:1:64:4:1 n1024-s0.25:gpuwaves:1024:0.25:32:1:64:4:1 n512-s0.25:gpuwaves:512:0.25:32:1:64:4:1 n4096-c.5:gpuwaves:4096:0.25:32:0.5:64:4:0.5
 n4096-q1:gpuwaves:4096:0.25:32:1:64:1:1 n4096-q8:gpuwaves:4096:0.25:32:1:64:8:1 n4096-q16:gpuwaves:4096:0.25:32:1:64:16:1 n4096-p1000:gpuwaves:4096:0.25:32:1:1000:4:1)
echo "${#sets} settings" > out/choices03.log
for part in 1 2; do
  four=("${(@)sets[$((part*4-3)),$((part*4))]}")
  for ps in 0-24 100-124; do
    while [ -e ../race/gpu-long-run ]; do sleep 2; done
    echo "victris-a2: choices of the wide waves, about a minute a piece, this one until $(date -v+90S +%T)" > gpu-in-use
    echo "$(date +%T) part $part, positions $ps" >> out/choices03.log
    metal-check/choices-5c71 arena-21 one-col/arena-21.json 1 $ps 655000 $four > out/choices03-$part-$ps.txt 2>> out/choices03.err
    echo "$(date +%T) ended with $?, $(grep -c '^TOLD' out/choices03-$part-$ps.txt) of 100" >> out/choices03.log
    mv gpu-in-use out/gpu-in-use.last
    sleep 4
  done
done
echo "done $(date +%T)" >> out/choices03.log
