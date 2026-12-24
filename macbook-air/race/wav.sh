#!/bin/zsh
# wav.sh TAG MAX BUDGET [args]: the wave model on lay0..2.ticks
cd /Users/me/Projects/victris/race/seven
for i in 0 1 2; do ../bin/fed/grow3-waves --list list.txt --ticks ../lay$i.ticks --ticks-order 1 --max $2 --waves 1 --budget $3 --one-bits 20 --threads 1 --out ../runs/wav_$1_$i.jsonl ${@:4} > ../runs/wav_$1_$i.err 2>&1 & done
wait
