#!/bin/bash
# waits until OUT has N games, the match has ended, or SECONDS are over
S=/Users/me/Projects/victris/scratch/netmatch; cd $S; T=$(( $(date +%s) + $2 ))
while [ $(grep -c '^GAME' g80-live.txt) -lt $1 ] && [ $(date +%s) -lt $T ] && kill -0 $(cat pid) 2>/dev/null; do sleep 5; done
date +%T; kill -0 $(cat pid) 2>/dev/null && echo running || echo ended
python3 -I score.py g80-live.txt; tail -2 run.err; memory_pressure -Q | tail -1; ls ../seven/kit/kit8/out/hard.*.jsonl | wc -l
