#!/bin/zsh
# load-launch.sh PID: when that has ended, by-launch.sh for two rounds beside 8 programs that only count (each ends by itself after 170 s), about the load of this morning
cd /Users/me/Projects/victris/split
while kill -0 $1 2>/dev/null; do sleep 1; done
b=(); for i in 1 2 3 4 5 6 7 8; do perl -e 'alarm 170; 1 while 1' & b+=$!; done
ROUNDS=2 ./by-launch.sh 999999 b
kill $b 2>/dev/null
