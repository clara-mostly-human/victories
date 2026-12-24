#!/bin/zsh
# after the hard columns: columns at 4 ticks that are missing, then pillars from the end
cd /Users/me/Projects/victris/race
while pgrep -f "strun.sh grow3-wave79 runs/left5_rev" > /dev/null; do sleep 1; done
export MOST=600 WAVE_TELL=3 WAVE_THREADS=5 WAVE_WINDOW=0 NODES=1.1 LASTS=0.7 CELLS=30 PLANS=120 TURNS=40 STRIPS=1.0 WAVE_GUESSES=0.45
MAP=columns-21 SIZE=40 ./alike.sh grow3-wave79 4 runs/left4.jsonl l4 --wave-stream 0.3 --wave-again 12 > runs/al_l4.txt 2>&1
SIZE=40 ARGS="--wave-stream 0.3 --wave-again 3" ./prodst.sh grow3-wave79 pillars-21 runs/pil_rev.jsonl 5 400 setups/out3/g 0 25 4 > runs/prod_pil.txt 2>&1
