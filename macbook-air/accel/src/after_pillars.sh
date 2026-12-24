#!/bin/zsh
# when the pillars training is done: its 500 games on 8 threads, and the real-clock checks beside them
cd /Users/me/Projects/victris/accel
while ! grep -q "in all" out/big-pillars.txt; do pgrep -f "mlx_big.py data/sp-pillars" >/dev/null || exit 1; sleep 1; done
cp data/pillars.w512x256.s1.json scout/big/pillars-21.json
nice -n 15 bin/match7 match pillars-21 data/pillars.w512x256.s1.json scout/wide/pillars-21.json 250 8 400 > out/m-pillars.txt 2>&1 &
ARENA_THINK=1 ARENA_MAPS=columns-21 bin/livearena3 --pairs 1 --seed 601 --threads 1 --a scout/gpu.json --b scout/control.json > out/chk4.txt 2>&1 &
ARENA_THINK=1 ARENA_MAPS=pillars-21 bin/livearena3 --pairs 1 --seed 602 --threads 1 --a scout/gpu-ponder.json --b scout/control-ponder.json > out/chk5.txt 2>&1 &
wait
