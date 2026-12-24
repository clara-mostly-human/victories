#!/bin/bash
# run.sh slow|fast THREADS: the setups list set aside for this Mac (4 ticks, no shots): `slow` from its end on the two slow cores, `fast` from its beginning at the lowest priority;
# what has an answer already is left out. Freeze with kill -STOP; ends with a kill, goes on when started again.
W=$1; N=$2; cd /Users/me/Projects/victris/scratch/seven/setups; mkdir -p $W; D=$PWD
[ -s $W/pid ] && kill -0 $(cat $W/pid) 2>/dev/null && { echo "$W runs already"; exit 1; }
python3 -I - $W <<'P'
import json, os, sys
w = sys.argv[1]; done = set()
for p in ('fast', 'slow'):
    if os.path.exists(p + '/answers.jsonl'):
        for l in open(p + '/answers.jsonl'):
            try: done.add(json.loads(l)['g'])
            except ValueError: pass
L = open('list.jsonl').readlines(); cut = len(L) * 4 // 5
part = L[:cut] if w == 'fast' else L[:cut - 1:-1]
open(w + '/list.jsonl', 'w').writelines(l for l in part if json.loads(l)['g'] not in done)
P
wc -l $W/list.jsonl
export RUST_MIN_STACK=268435456; how="nice -n 19"; [ $W = slow ] && how="taskpolicy -b"
cd $W; nohup $how $D/grow3 --situations list.jsonl --max 4 --bound 1 --no-shots 1 --ties 0 --values 12 --budget 20 --threads $N --entries 4000000 --one-bits 22 --near-bits 22 --pairs 0 --append 1 --out answers.jsonl >> run.log 2>&1 &
echo $! > pid
