#!/bin/zsh
# wall.sh TAG MAX TICKS [args]: like wv.sh, but with every shot
cd /Users/me/Projects/victris/race/seven
../bin/fed/${BIN:-grow3-wave6} --list list.txt --ticks ../$3 --ticks-order 1 --maxdist 99 --max $2 --wave ${N:-64} --one-bits 20 --threads 1 --out ../runs/wv_$1.jsonl ${@:4} > ../runs/wv_$1.err 2>&1
