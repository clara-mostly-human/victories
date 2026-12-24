#!/bin/bash
# after the last v10 games: the open-map self-play (two short trials, then the faster goes on), and once that has chosen,
# solver df8eab5c7 on the 40 known positions; if every worth is the same the fill with ties starts beside the self-play
S=/Users/me/Projects/victris/scratch
while pgrep -f '[.]/all4[.]sh' > /dev/null; do sleep 2; done
echo "$(date +%T) v10 games ended"
pkill -f 'watch4[.]sh'; cd $S; nohup ./watch5.sh > watch5.out 2>&1 &
cd $S/selfplay/run; nohup caffeinate -is ./arena.sh 4.1 > arena.out 2>&1 &
sleep 5; until grep -q 'going on with' $S/selfplay/run/arena.out; do sleep 2; pgrep -f '[.]/arena[.]sh' > /dev/null || break; done
cat $S/selfplay/run/arena.out
$S/open-map/check-df8e/run.sh; cat $S/open-map/check-df8e/result.txt
cd $S/open-map
if [ "$(grep -c ' different 0 ' check-df8e/result.txt)" = 2 ] && grep -q '^new: code 0' check-df8e/result.txt; then
  rm -f stop; echo 4 > threads
  nohup ./fill5.sh 60 > fill5.out 2>&1 &
  echo "$(date +%T) fill with ties started"
else echo "$(date +%T) the worths differ or it failed: no fill"; fi
