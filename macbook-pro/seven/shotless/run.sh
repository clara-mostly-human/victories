#!/bin/bash
# run.sh slow|fast THREADS: the positions without shots. `slow`: on the two slow cores, the last 780 from the end of the list, 36 s a position;
# `fast`: on the fast ones, from its beginning, 12 s. Goes on where it was: what has an answer in either part is left out. Freeze with kill -STOP.
W=$1; N=$2; cd /Users/me/Projects/victris/scratch/seven/shotless; mkdir -p $W; D=$PWD
[ -s $W/pid ] && kill -0 $(cat $W/pid) 2>/dev/null && { echo "$W runs already"; exit 1; }
python3 -I - $W <<'P'
import json, sys, os
w = sys.argv[1]; done = set()
name = lambda v: (v['g'], v['state']['tick'], v['x'])
for p in ('fast', 'slow'):
    f = p + '/answers.jsonl'
    if os.path.exists(f):
        for l in open(f):
            try: v = json.loads(l)
            except ValueError: continue
            done.add((v['g'], v['t'], v['x']))
L = [l for l in open('m1max-shotless.jsonl')]
cut = len(L) - 780
part = L[:cut] if w == 'fast' else L[:cut - 1:-1]
open(w + '/list.jsonl', 'w').writelines(l for l in part if name(json.loads(l)) not in done)
P
wc -l $W/list.jsonl
export RUST_MIN_STACK=268435456; B=12; how="nice -n 19"; [ $W = slow ] && { B=36; how="taskpolicy -b"; }
cd $W; nohup $how $D/grow3 --situations list.jsonl --max 7 --bound 1 --ties 1 --budget $B --growth 10 --threads $N --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 \
  --store m1max-$W.store --store-min 3 --store-merge 500000 --append 1 --out answers.jsonl >> run.log 2>&1 &
echo $! > pid
