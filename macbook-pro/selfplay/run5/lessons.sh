#!/bin/bash
# columns lessons with shots without sight (LIVE=1), teacher columns-steps-plain; 512 games at once (256 left the GPU with batches so small that it did 260k to 310k lines a second)
S=/Users/me/Projects/victris/scratch; cd $S/selfplay/run5
echo "$(date +%T) self-play starts"
LIVE=1 QUICK=800 MEM=12 ./batchplay lessons columns-21 nets/columns-steps-plain.json columns-21-cover 8 512 12800 150000500 4 > columns-21-cover.log 2>&1
echo "$(date +%T) SELF-PLAY ENDED, code $?"
