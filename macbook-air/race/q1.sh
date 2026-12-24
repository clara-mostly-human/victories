#!/bin/zsh
# freezes the fill, always thaws it at the end
cd /Users/me/Projects/victris/race
trap '../fill/resume.sh' EXIT INT TERM
../fill/pause.sh; sleep 1
export BIN=bin/fed/grow3
python3 one.py h-base --threads 10
PARTS=64 python3 one.py h-feed --threads 10 --feeders 3 --solves 64
grep -E "WRONG|feed|gpu:" runs/h-feed.err | cut -c1-900
python3 cmp2.py runs/h-base.jsonl runs/h-feed.jsonl
