#!/bin/bash
# the second round of ways to cut up the network's work, alone on the GPU
S=/Users/me/Projects/victris/scratch
until grep -q '^exit' $S/build-cuts2.log; do sleep 1; done
$S/net-cuts2/net-cuts/run.sh $S/live/nets > $S/net-cuts2/net-cuts2-m1max.txt 2> $S/net-cuts2/run-err.txt
