#!/bin/zsh
# lg91.sh: one game of the real program with the limit against v18, logs kept, when nobody else needs the GPU
cd /Users/me/Projects/victris/split/join/games; source ./theirs.sh; mark=/Users/me/Projects/victris/split/gpu-in-use
n=0; while true; do if theirs || [[ -e $mark ]]; then n=0; else n=$((n+1)); [[ $n -ge 10 ]] && break; fi; sleep 1; done
echo "one check game, split/join, until $(date -v+6M +%H:%M)" > $mark
VICTRIS_SIM=/Users/me/Projects/victris/split/join/w4/sim/arena-sim.mjs MAP_FROM=1 node duel-log.mjs --a ../rel/marshal-u --a-playbooks st18u.book.json --b ../rel/marshal-u --b-playbooks st18.book.json --games 1 --workers 1 --seed 91 --max-load 99 > lg91.txt 2> lg91.err
mv $mark $mark.join-last; date >> lg91.txt
