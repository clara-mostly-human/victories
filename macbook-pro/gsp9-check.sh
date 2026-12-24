#!/bin/bash
# gsp9-check.sh: gsp9's own check on this Mac's GPU, with the training paused and the solver away; both go on afterwards
S=/Users/me/Projects/victris/scratch; . $S/env.sh; Q=$S/seven/queue; say() { echo "$(date +%T) $*"; }
cd $S/gsp9; mkdir -p nets out in; cp $S/gsp1/gsp/nets/*.json nets/; (cd field-marshal && nice -n 19 cargo test --release -p victris-forest --no-run 2>&1 | tail -2)
back() { (cd $S/gsp1/gsp; ./run.sh go); cd $Q; echo 1 > most; [ $(pgrep -f 'work2.sh fast$' | wc -l) -eq 0 ] && ./more.sh 1; say "training and solver on again"; }
trap back EXIT
(cd $Q; echo 0 > most; ./yield-some.sh 9); (cd $S/gsp1/gsp; ./run.sh pause); say check; ./m1max.sh check; say "check over"; memory_pressure -Q | tail -1
