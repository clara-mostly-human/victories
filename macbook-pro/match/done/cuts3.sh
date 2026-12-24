#!/bin/bash
# the third round of ways to cut up the network's work, alone on the GPU
S=/Users/me/Projects/victris/scratch
until grep -q '^exit' $S/build-cuts3.log; do sleep 1; done
$S/net-cuts3/net-cuts/run.sh $S/live/nets > $S/net-cuts3/net-cuts3-m1max.txt 2> $S/net-cuts3/run-err.txt
