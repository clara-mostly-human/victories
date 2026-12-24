#!/bin/zsh
# the second half (settings 16 to 30, from the back) of gpu-search/waves/02-choices.sh, in pieces of about a minute, only while nobody else times on the GPU
cd /Users/me/Projects/victris/split
sets=()
for w in 512 1024 2048 4096; do for s in 0.25 0.05 0.02; do for c in 1 4; do sets+=("g$w-s$s-c$c:gpuwaves:$w:$s:32:$c:64:4:1"); done; done; done
for g in 0.25 0.5 2; do sets+=("g2048-s0.05-c4-g$g:gpuwaves:2048:0.05:32:4:64:4:$g"); done
for q in 2 8 16; do sets+=("g2048-s0.05-c4-q$q:gpuwaves:2048:0.05:32:4:64:$q:1"); done
echo "${#sets} settings" > out/choices02.log
for last in 30 27 24 21 18; do
  three=("${sets[$last]}" "${sets[$((last-1))]}" "${sets[$((last-2))]}")
  for ps in 0-24 100-124; do
    while [ -e ../race/gpu-long-run ]; do sleep 2; done
    echo "victris-a2: choices of the wide waves, about a minute a piece, this one until $(date -v+75S +%T)" > gpu-in-use
    echo "$(date +%T) $ps ${three[*]}" >> out/choices02.log
    metal-check/choices-m3dad arena-21 one-col/arena-21.json 1 $ps 655000 $three > out/choices02-$last-$ps.txt 2>> out/choices02.log
    echo "$(date +%T) ended with $?, $(grep -c '^TOLD' out/choices02-$last-$ps.txt) of 75" >> out/choices02.log
    mv gpu-in-use out/gpu-in-use.last
    sleep 4
  done
done
echo "done $(date +%T)" >> out/choices02.log
