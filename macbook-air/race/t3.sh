#!/bin/zsh
# t3.sh NAME BIN...: all 108 at 3 ticks
cd /Users/me/Projects/victris/race; n=$1; shift
for b in "$@"; do BIN=grow3-$b QOS=25 ./at.sh ${n}_$b 3 g5.txt all108.txt --mill-solves 32 --mill-trust 1000; python3 - ${n}_$b <<'P'
import json,sys
f=sys.argv[1]
for l in open(f'runs/{f}.err'):
    if l.startswith('{"mill"'):
        m=json.loads(l)['mill']; r=m['rounds']
        print(f,{k:m[k] for k in ('ones','duos','cells','played','rounds','missing')}, 'gpu s',round(m['lines_ms']/1e3,2))
P
python3 cmp2.py runs/c108.jsonl runs/${n}_$b.jsonl | tail -3 | tr '\n' ' '; echo; done
