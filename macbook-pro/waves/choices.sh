#!/bin/bash
# the settings of gpu-search/waves/02-choices.sh, one of them for each number given: choices.sh OUT 1 2 3 ...
# (3dad4a2a6 with the mended add_kid)
out=$1; shift; all=()
for w in 512 1024 2048 4096; do for s in 0.25 0.05 0.02; do for c in 1 4; do all+=("g$w-s$s-c$c:gpuwaves:$w:$s:32:$c:64:4:1"); done; done; done
for g in 0.25 0.5 2; do all+=("g2048-s0.05-c4-g$g:gpuwaves:2048:0.05:32:4:64:4:$g"); done
for q in 2 8 16; do all+=("g2048-s0.05-c4-q$q:gpuwaves:2048:0.05:32:4:64:$q:1"); done
for i in "$@"; do
  echo "$(date +%T) $i ${all[$((i-1))]}" >> $out.log
  /Users/me/Projects/victris/scratch/waves/bin/choices-mended arena-21 /Users/me/Projects/victris/scratch/live/nets/arena-21.json 1 0-24,100-124 655000 "${all[$((i-1))]}" >> $out 2>> $out.log || echo "setting $i broke" >> $out.log
done
echo "$(date +%T) end" >> $out.log
