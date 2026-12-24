#!/bin/sh
# solver-start.sh MEMORY_MB: the position solver on the part of its list that has no answer yet
cd /Volumes/Projects/victris-solve1-run; [ -e /Volumes/Projects/victris/data/run/batch.pause ] && { echo "batch.pause is there"; exit 1; }
pgrep -f "grow3 --situations" >/dev/null && { echo "runs already"; exit 1; }
N=$(wc -l < mini-shotless-answers.jsonl | tr -d ' ')
python3 -I - $N <<'P' || exit 1
import json,sys
n=int(sys.argv[1]); a=[json.loads(l) for l in open('mini-shotless-answers.jsonl')]; s=[json.loads(next(f)) for f in [open('mini-shotless.jsonl')] for _ in range(n)]
sys.exit(0 if len(a)==n and sorted(x['g'] for x in a)==sorted(x['g'] for x in s) else print('answers and list do not match') or 1)
P
tail -n +$((N+1)) mini-shotless.jsonl > mini-rest.jsonl; echo "answered $N, left $(wc -l < mini-rest.jsonl)"
RUST_MIN_STACK=268435456 nohup taskpolicy -b ./grow3 --situations mini-rest.jsonl --max 7 --bound 1 --ties 0 --values 12 --budget 36 --growth 10 --threads 1 --entries 2000000 --one-bits 20 --near-bits 20 --pairs 0 --memory $1 --store mini.store --store-min 4 --store-merge 500000 --append 1 --out mini-shotless-answers.jsonl > mini.log 2>&1 &
echo $! > solver.pid
