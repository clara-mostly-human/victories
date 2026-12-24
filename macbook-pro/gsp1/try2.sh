#!/bin/bash
# try2.sh: after the game under way: set A on hold, my solvers off, speed and steps with the smaller limits, then all of it on again
S=/Users/me/Projects/victris/scratch; cd $S/gsp1; touch $S/play/sets1/hold
while pgrep -f 'src-2bf7/field-marshal/target/release/examples/play' > /dev/null; do sleep 1; done
(cd $S/seven/queue; ./yield.sh; mv stop-extras stop-extras.gsp); sleep 6
mkdir -p first; mv gsp/out/pillars.* others.txt first/ 2>/dev/null
STORE=5 LIMIT=9 GAMES=192 ./three.sh speed steps > try2.print 2>&1
(cd $S/seven/queue; mv stop-extras.gsp stop-extras; ./more.sh 3); rm $S/play/sets1/hold; echo "$(date +%T) all on again" >> try2.print
