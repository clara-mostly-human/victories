#!/bin/sh
# after the sixth round: ends the running plan before its line-ups with GPU test bots, then two rounds with the engine bot at background priority: tail-end.sh PID
n() { awk '$1>1798041600' parts.log | grep -A1 "bots 0 1$" | grep -c end; }
while [ "$(n)" -lt 6 ] && kill -0 $1 2>/dev/null; do sleep 1; done
kill -9 $1; pkill -f "cores.py cores.log"; sleep 1; for p in $(pgrep -f "examples/speed .*scout-nets"); do kill $p; done
echo "the plan ended after $(n) rounds"; date -u +%T
python3 -I cores.py cores.log & C=$!; trap 'kill $C' EXIT INT TERM
rest() { echo "$(date +%s) bots 0 0" >> parts.log; sleep 33; echo "$(date +%s) end" >> parts.log; }
for i in 1 2; do rest; sh gob.sh bots 0 1; sleep 5; done; rest
