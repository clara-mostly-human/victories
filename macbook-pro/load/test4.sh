#!/bin/bash
# lines a move of the three columns networks, each alone, at nice 5 and nice 10; starts when no match is running
S=/Users/me/Projects/victris/scratch; cd $S/load
while pgrep -x netmatch-2 > /dev/null; do sleep 1; done; echo "$(date +%T) start"
for r in 1 2; do for n in $S/live/nets nets-g80 nets-g100; do
  ./speed $n 150 0 1200000 24 2t8h128w2048n512 2>&1 | grep '^columns' | cut -c1-110 | sed "s|^|nice 5 $(basename $n) |"
done; done
nice -n 5 ./speed nets-g100 150 0 1200000 24 2t8h128w2048n512 2>&1 | grep '^columns' | cut -c1-110 | sed 's/^/nice 10 g100 /'
nice -n 5 ./speed $S/live/nets 150 0 1200000 24 2t8h128w2048n512 2>&1 | grep '^columns' | cut -c1-110 | sed 's/^/nice 10 live /'
echo "$(date +%T) end"
