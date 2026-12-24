#!/bin/zsh
cd /Users/me/Projects/victris/race
while kill -0 91640 2>/dev/null; do sleep 1; done
export WAVE_WINDOW=0 NODES=1.7 LASTS=1.3 CELLS=60 PLANS=180 TURNS=90 STRIPS=1.6 WAVE_GUESSES=0.45 WAVE_THREADS=8 MOST=100
SIZE=300 ./prod.sh grow3-wave72 columns-21 setups/in1/setups-columns-12hp-check5.jsonl 4 1000 setups/out1/check5.d4 0 9 > runs/prod_c4.txt 2>&1
MOST=120 SIZE=100 ./prod.sh grow3-wave72 columns-21 setups/in1/setups-columns-12hp-check5.jsonl 5 300 setups/out1/check5.d5 0 30 > runs/prod_c5.txt 2>&1
