#!/bin/zsh
# d=1 answer from the table + bounds without the table (a0b-last) beside a0b-write, then 4 ticks
cd /Users/me/Projects/victris/race
B=$PWD/bin
BIN=$B/a0b-write/grow3 python3 one.py e-write1 --threads 10
BIN=$B/a0b-last/grow3 python3 one.py e-last1 --threads 10
BIN=$B/a0b-last/grow3 python3 one.py e-last2 --threads 10
BIN=$B/a0b-write/grow3 python3 one.py e-write2 --threads 10
python3 check.py runs/e-last1.jsonl; python3 cmpref.py ref-547.txt runs/e-last1.jsonl
(sleep 5; sample grow3 8 -file runs/e-last-prof.sample >/dev/null 2>&1) &
BIN=$B/a0b-last/grow3 python3 one.py e-last3 --threads 10
wait
(sleep 12; sample grow3 8 -file runs/e-max4-prof.sample >/dev/null 2>&1) &
MAX=4 LIST=g5.txt BIN=$B/a0b-last/grow3 python3 one.py e-max4 --threads 10
wait
MAX=4 LIST=g5.txt BIN=$B/a0b-write/grow3 python3 one.py e-max4w --threads 10
python3 cmp2.py runs/e-write1.jsonl runs/e-last1.jsonl; python3 cmp2.py runs/e-max4w.jsonl runs/e-max4.jsonl; date; echo SEQ DONE
