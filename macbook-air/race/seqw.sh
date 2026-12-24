#!/bin/zsh
# write fix on a0bf36f5e: check, time beside the unmodified build, profile
cd /Users/me/Projects/victris/race
while [ $(date +%H%M%S) -lt 213100 ]; do sleep 0.2; done
W=$PWD/bin/a0b-write/grow3 O=$PWD/bin/a0b-orig/grow3
BIN=$W python3 one.py d-write10 --threads 10
python3 check.py runs/d-write10.jsonl; python3 cmpref.py ref-547.txt runs/d-write10.jsonl
BIN=$O python3 one.py d-orig10 --threads 10
(sleep 6; sample grow3 8 -file runs/d-write-prof.sample >/dev/null 2>&1) &
BIN=$W python3 one.py d-write10b --threads 10
wait; date; echo SEQ DONE
