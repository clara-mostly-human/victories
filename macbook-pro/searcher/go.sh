#!/bin/bash
# go.sh fast|slow THREADS FIRST GAMES: a part of the setups match (run.sh both 4000): `fast` at the lowest priority on the fast cores, `slow` on the two slow ones only;
# ended under 18% free memory or by a file `stop` or `stop-PART`
S=/Users/me/Projects/victris/scratch; K=$S/searcher; cd $K; w=$1; mkdir -p work-$w; export WORK=$K/work-$w ARENA=$K/target/release/arena ARENA_REPLAYS=$K/games
all() { for c in $(pgrep -P $1); do all $c; done; kill $1 2>/dev/null; }
how="nice -n 19"; [ $w = slow ] && how="taskpolicy -b"
echo "$(date +%T) begin $w with $2 threads at $3, $4 games" >> go.log
$how bash run.sh both 4000 $3 $4 $2 >> run-$w.out 2>&1 & p=$!; echo $p > pid-$w
while kill -0 $p 2>/dev/null; do
  f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
  if [ "${f:-100}" -lt 18 ] || [ -e stop ] || [ -e stop-$w ]; then echo "$(date +%T) $w ended with $f% free" >> go.log; all $p; fi
  sleep 3
done
echo "$(date +%T) $w over" >> go.log
