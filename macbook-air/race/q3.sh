#!/bin/zsh
export BIN=bin/fed/grow3 LIST=g5.txt
PARTS=250 python3 one.py i-bench --threads 10 --feeders 3 --solves 64 --feed-bench 100000 --out runs/i-bench.jsonl
cat runs/i-bench.log 2>/dev/null
