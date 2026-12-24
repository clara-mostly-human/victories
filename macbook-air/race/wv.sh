#!/bin/zsh
# wv.sh TAG MAX TICKS [args]: whole games in waves on the GPU, checked against the engine
cd /Users/me/Projects/victris/race/seven
../bin/fed/${BIN:-grow3-wave6} --list list.txt --ticks ../$3 --ticks-order 1 --maxdist 99 --max $2 --wave ${N:-64} --one-bits 20 --threads 1 --few-side 3 --few-ring -1 --out ../runs/wv_$1.jsonl ${@:4} > ../runs/wv_$1.err 2>&1
