#!/bin/zsh
# gtest.sh BIN FILE TAG "ENV" "ARGS": hard positions of the columns list with the stream, counted
cd /Users/me/Projects/victris/race; export MAP=columns-21 MOST=600 SIZE=12 WAVE_TELL=3 WAVE_THREADS=5 WAVE_WINDOW=0 NODES=1.1 LASTS=0.7 CELLS=30 PLANS=150 TURNS=40 STRIPS=1.0 WAVE_GUESSES=0.45
env ${=4} ./alike.sh $1 5 $2 $3 --wave-stream 0.3 --wave-again 12 ${=5} > runs/al_$3.txt 2>&1
echo "$3 $1 $4 $5: $(grep real runs/al_$3.err | awk '{print $1}') s"; python3 gcount.py runs/al_$3.err runs/al_$3.jsonl 5; python3 stvs.py runs/al_$3.jsonl 5 ${CMP:-runs/hard_cmp.jsonl}
