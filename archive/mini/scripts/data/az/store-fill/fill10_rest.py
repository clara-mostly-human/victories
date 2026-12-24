#!/usr/bin/env python3
# The arena10 list less the games every arena10.N.jsonl has finished (the last game of each file may be cut: it stays).
import json,glob,os,sys
D=os.path.dirname(os.path.abspath(__file__))
done=set()
for f in sorted(glob.glob(f'{D}/arena10.*.jsonl')):
    order=[]
    for l in open(f):
        try: d=json.loads(l)
        except Exception: continue
        if isinstance(d,dict) and d.get('g') and (not order or order[-1]!=d['g']): order.append(d['g'])
    done.update(order[:-1])
for p in open(f'{D}/arena9-list.txt'):
    if os.path.splitext(os.path.basename(p.strip()))[0] not in done: sys.stdout.write(p)
