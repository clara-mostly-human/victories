#!/bin/zsh
# bb82f28ba beside bb82f28ba + the two last-tick patches; profile; sizes; then 4 ticks
cd /Users/me/Projects/victris/race
B=$PWD/bin; P=bb8; Q=bb8-last
BIN=$B/$P/grow3 python3 one.py g-$P-1 --threads 10
BIN=$B/$Q/grow3 python3 one.py g-$Q-1 --threads 10
BIN=$B/$Q/grow3 python3 one.py g-$Q-2 --threads 10
BIN=$B/$P/grow3 python3 one.py g-$P-2 --threads 10
python3 check.py runs/g-$Q-1.jsonl; python3 cmpref.py ref-547.txt runs/g-$Q-1.jsonl; python3 cmp2.py runs/g-$P-1.jsonl runs/g-$Q-1.jsonl
(sleep 3; sample grow3 6 -file runs/g-last-prof.sample >/dev/null 2>&1) &
BIN=$B/$Q/grow3 python3 one.py g-$Q-3 --threads 10
wait
BIN=$B/bench/grow3 LIST=g5.txt python3 one.py g-bench --threads 1; grep BENCH runs/g-bench.err
(sleep 6; sample grow3 8 -file runs/g-max4-prof.sample >/dev/null 2>&1) &
MAX=4 LIST=g5.txt BIN=$B/$Q/grow3 python3 one.py g-max4 --threads 10
wait
python3 cmp2.py runs/e-max4.jsonl runs/g-max4.jsonl
date; echo SEQ DONE
