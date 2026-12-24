#!/bin/bash
# look.sh [N]: the training's last N minutes in short, what waits to be sent, the memory, my solvers
cd /Users/me/Projects/victris/scratch/gsp1
grep '^forest' gsp/run/game.log | tail -${1:-15} | sed 's/^forest, \([0-9]*\) s: \([0-9]*\) games over.*turns; \([0-9]*\) MB.* \([0-9]*\) lines a second, \([0-9]*\) waves, \([0-9]*\) lines and \([0-9]*\) trees.*did not fit \([0-9]*\) shots, \([0-9]*\) frosts, [0-9]* too far.*/\1 s: \2 games, \3 MB, \4 lines\/s, \5 waves, \7 trees, did not fit \8 shots, \9 frosts/'
tail -4 gsp/run/log; ls -l gsp/out | awk '/txz/ {print $5,$9}'; ls gsp/held; tail -1 gsp/root/pillars-21/lessons/leak.txt
tail -1 mem.log | cut -c1-190; tail -n +3 level.log | tail -4 | cut -c1-200
echo "frost of file 53: $(ls ../seven/queue/out | grep -c 'setfr9p-0\(2[4-9]\|3\)') done, $(pgrep -f 'work2.sh fast' | wc -l) solvers"; tail -3 ../seven/queue/beside.log; date +%T
