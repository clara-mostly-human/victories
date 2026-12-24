#!/bin/zsh
export BIN=bin/fed/grow3 LIST=g5.txt
PARTS=40 python3 one.py h-base --threads 10
PARTS=250 python3 one.py h-feed --threads 10 --feeders 3 --solves 64
grep -E "WRONG|feed|gpu:" runs/h-feed.err | cut -c1-900
python3 cmp2.py runs/h-base.jsonl runs/h-feed.jsonl
