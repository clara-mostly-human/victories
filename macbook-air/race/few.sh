#!/bin/zsh
# few.sh TAG MAX BUDGET TICKS ring...: floors and ceilings with few lines for one side
cd /Users/me/Projects/victris/race/seven
for ring in ${@:5}; do for side in 1 2; do
rm -f ../runs/few_$1_$ring$side.jsonl
../bin/fed/grow3-layers --list list.txt --ticks ../$4 --ticks-order 1 --maxdist 99 --max $2 --bound 1 --entries 6000000 --threads 1 --budget $3 --growth 4 --one-bits 22 --near-bits 0 --holds 0 --few-side $side --few-ring $ring --out ../runs/few_$1_$ring$side.jsonl > /dev/null 2> ../runs/few_$1_$ring$side.err &
done; done
wait
