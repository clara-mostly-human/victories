#!/bin/zsh
# match500.sh A.json B.json OUT [LINES] [PAIRS]: columns, both seats, with the live bots' shots, every position read on the GPU
cd /Users/me/Projects/victris/accel
LIVE=1 AT_ONCE=${AT_ONCE:-64} exec nice -n 5 bin/match12 match columns-21 $1 $2 ${5:-250} 4 ${4:-400} >> $3 2>&1
