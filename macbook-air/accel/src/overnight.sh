#!/bin/zsh
# overnight.sh TEACHER.json HOURS: columns lessons at 3,200 lines a position into data/les-col, a file for every 500 games.
# MEM: above that many GB it plays fewer games at once (240 games take about 2 GB). To stop it: touch data/les-col/stop (within a second). Starting it again goes on after the games there are.
cd /Users/me/Projects/victris/accel
mkdir -p data/les-col; rm -f data/les-col/stop
last=$(ls data/les-col/g*.az 2>/dev/null | tail -1 | sed 's/.*g0*\([0-9][0-9]*\)\.az/\1/')
first=$(( ${last:--2} * 500 + 1000 ))
shasum -a 256 $1 >> data/les-col/teacher.txt
MEM=4 exec nice -n 5 bin/lessons3 lessons columns-21 $1 data/les-col 6 240 3200 $first $2 >> out/les-col.txt 2>&1
