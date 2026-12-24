#!/bin/sh
# kept.sh FIRST_GAME GAMES : what each decision loses by way of choosing lines, over whole games with kept trees, on
# every core. One output line a game: safe to read or stop at any time. python3 kept.py out/kept-*.txt puts files together.
cd "$(dirname "$0")"; mkdir -p out; O=out/kept-$1.txt
S="4000,0 4000,84,0 4000,84,0,0,0,0,1,1 4000,84,0,0,0,0,1,1,0.25 4000,84,0,0,0,0,1,1,1"
echo "SETS $S" > $O
./engine/target/release/examples/kept arena-21 w128x64.s1.json $2 $(getconf _NPROCESSORS_ONLN) 20000 $1 $S >> $O 2>&1
python3 kept.py $O
