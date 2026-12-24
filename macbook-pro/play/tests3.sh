#!/bin/bash
# three tests of the match program itself, one after another (stop: ends after the running one)
cd /Users/me/Projects/victris/scratch/play
W=2t8h128w2048n512
run() { [ -e stop ] && exit; echo "== $*" >> tests3.txt; PLAY_SAY=0.3 ./play-12 "$@" >> tests3.txt 2>> tests3.log; }
run columns-21 ../live/nets/columns-21.json 3 1 150 $W $W
run columns-21 ../live/nets/columns-21.json 1 1 150 $W w8192k2
run pillars-21 ../live/nets/pillars-21.json 1 1 150 $W w8192k2
