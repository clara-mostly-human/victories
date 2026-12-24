#!/bin/zsh
# cpub.sh TAG MAX BUDGET TICKS: the CPU solver on the same small game (one shot a move, aimed at the other's tile)
cd /Users/me/Projects/victris/race/seven
../bin/fed/grow3-wave6 --list list.txt --ticks ../$4 --ticks-order 1 --maxdist 99 --max $2 --few-side 3 --few-ring -1 --near-bits 0 --holds 0 --budget $3 --one-bits 22 --threads 3 --bound 1 --out ../runs/cpub_$1.jsonl ${@:5} > ../runs/cpub_$1.err 2>&1
