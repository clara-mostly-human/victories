#!/bin/bash
# after.sh: when the chip check of 0d6995e31 is over, gsp13 trains again (160 games; the file slice says how many lines a tree)
S=/Users/me/Projects/victris/scratch; . $S/env.sh; until ! pgrep -f 'bundle/check2.sh' > /dev/null; do sleep 1; done; echo "$(date +%T) chip check over"
cd $S/gsp11; GAMES=160 ./run.sh; (nohup $S/gsp1/mem.sh >> $S/gsp1/mem.log 2>&1 &); echo 1 > $S/seven/queue/most; echo "$(date +%T) after.sh over"
