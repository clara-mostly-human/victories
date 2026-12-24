# where.py LIST OUT.jsonl: highest list index (1-based) with output, and how many games have any output
import json,sys
order=[l.strip().split('/')[-1].replace('.jsonl','') for l in open(sys.argv[1]) if l.strip()]
idx={g:i+1 for i,g in enumerate(order)}
seen=set()
for l in open(sys.argv[2]):
    try: seen.add(json.loads(l)['g'])
    except Exception: pass
ix=sorted(idx[g] for g in seen if g in idx)
print(f"games with output {len(ix)} of {len(order)}; highest index {ix[-1] if ix else 0} ({order[ix[-1]-1] if ix else '-'}); all of 1..{next((i for i in range(1,len(order)+1) if i not in set(ix)),len(order)+1)-1} started")
