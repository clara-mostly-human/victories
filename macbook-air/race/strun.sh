#!/bin/zsh
# strun.sh BIN FILE TAG "ENV" "ARGS": a stream over FILE at 5 ticks, against the answers of the production run
cd /Users/me/Projects/victris/race; export MAP=columns-21 MOST=600 SIZE=40 WAVE_TELL=3 WAVE_THREADS=5 WAVE_WINDOW=0 NODES=1.1 LASTS=0.7 CELLS=30 PLANS=130 TURNS=40 STRIPS=1.0 WAVE_GUESSES=0.45
env ${=4} ./alike.sh $1 5 $2 $3 --wave-stream 0.3 --wave-again 12 ${=5} > runs/al_$3.txt 2>&1
echo "== $4 $5: $(grep real runs/al_$3.err | awk '{print $1}') s, $(grep -c 'go again' runs/al_$3.err) solves; $(grep -c 'short: Some' runs/al_$3.err) ended for room; kept $(grep -o 'left: [0-9]*' runs/al_$3.err | cut -c7- | sort -n | tail -1)"; python3 stvs.py runs/al_$3.jsonl 5 setups/out1/r2.06.jsonl
