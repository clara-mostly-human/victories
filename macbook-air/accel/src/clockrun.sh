#!/bin/zsh
# clockrun.sh NAME MAP SEED A B PAIRS TIMES: real-clock games of two playbooks, 1 thread, results added to out/clk-NAME.txt
cd /Users/me/Projects/victris/accel
for i in $(seq 0 $(($7 - 1))); do
  ARENA_THINK=1 ARENA_MAPS=$2 bin/livearena5 --pairs $6 --seed $(($3 + 100 * i)) --threads 1 --a scout/$4.json --b scout/$5.json >> out/clk-$1.txt 2>&1
done
