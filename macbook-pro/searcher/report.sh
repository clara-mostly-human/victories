#!/bin/bash
# report.sh GAMES SECONDS: waits until so many games of the setups match are saved (or the time is up), then prints its score with hp, its lines for 16 games, and how 110 against 90 stands
S=/Users/me/Projects/victris/scratch; cd $S/searcher; T=$(( $(date +%s) + $2 ))
n() { ls games | wc -l | tr -d ' '; }
until [ $(n) -ge $1 ] || [ $(date +%s) -gt $T ] || ! pgrep -x arena > /dev/null; do sleep 5; done
H=$(date +%H%M); date +%T; $S/tools/recount games | tail -3
mkdir -p sent; { echo "setups match on the M1 Max: both (A) against v17, 4,000 lines a move, 8512be8f7; first start, then the arena's line for 16 games"; cat out/both-4000.txt 2>/dev/null; echo; $S/tools/recount games | tail -3; } > sent/setups-4000-$H.txt; cat out/both-4000.txt 2>/dev/null; echo "file sent/setups-4000-$H.txt"
cd $S/netmatch; [ -s p110-p90.txt ] && { python3 -I score.py p110-p90.txt | cut -c1-150; python3 -I counts.py p110-p90.txt; python3 -I lines.py p110-p90.txt | tail -5; }
memory_pressure -Q | tail -1; $S/load/cores 10; cat $S/searcher/go.log | tail -3
