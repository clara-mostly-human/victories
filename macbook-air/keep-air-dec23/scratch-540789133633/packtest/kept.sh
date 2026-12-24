#!/bin/sh
# kept.sh FIRST_GAME GAMES : what each decision loses by way of choosing lines, over whole games with kept trees, on
# every core. 4,000 lines a tick, judged by a search of 20,000 more a tick. One output line a game, so a run can be
# read, or stopped, at any time. Different machines take different FIRST_GAME; then: python3 kept.py out/kept-*.txt
cd "$(dirname "$0")"; mkdir -p out; O=out/kept-$1.txt
S="4000,0 2000,0 4000,21,0 4000,84,0 4000,21,1 4000,84,0,1 4000,84,0,0,0.5"
echo "SETS $S" > $O
./engine/target/release/examples/kept arena-21 w128x64.s1.json $2 $(getconf _NPROCESSORS_ONLN) 20000 $1 $S >> $O 2>&1
python3 kept.py $O
