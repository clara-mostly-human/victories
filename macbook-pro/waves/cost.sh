#!/bin/bash
# after the games of full.sh: what a dropped line costs the GPU, nothing else running (timed.sh pauses the solving)
S=/Users/me/Projects/victris/scratch
while pgrep -f '^/bin/bash ./full.sh' > /dev/null; do sleep 2; done
for n in 100000 400000 1000000; do $S/timed.sh $S/waves/cost-$n.txt $S/waves/bin/cost-20 $S/live/nets columns-21,pillars-21 10 $n; done
