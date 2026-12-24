#!/bin/bash
# tree.sh FOLDER LINE TICKS: the position on that line of lay.ticks with every shot, solved, into race/FOLDER
cd "$(dirname "$0")"; mkdir -p $1; sed -n $2p lay.ticks > runs/tree.$2
WAVE_TREE=$PWD/$1 BIN=grow3-wave9 N=1 ./wall.sh t$2 $3 runs/tree.$2 --wave-check 1 --wave-nodes 2 --wave-lasts 1.5 --wave-strips 2.5 --wave-asked 1 --wave-cells 80 --wave-misses 4 --wave-from 2 --wave-most 150 --wave-tries 6
python3 went.py t$2 | tail -2; cat $1/n.txt; du -sh $1
