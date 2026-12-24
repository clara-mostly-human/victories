import json, sys
# costly_where.py COSTLY.txt OUT.jsonl [more.jsonl]: how far down the costly list the run has got
order = [tuple(l.split()[:2]) for l in open(sys.argv[1]) if l.strip()]
done = set()
for f in sys.argv[2:]:
    for l in open(f):
        try: o = json.loads(l)
        except Exception: continue
        done.add((o['g'], str(o['real_turn']['tick'])))
idx = [i + 1 for i, k in enumerate(order) if k in done]
first_gap = next((i + 1 for i, k in enumerate(order) if k not in done), None)
print(f"{len(idx)} of {len(order)} lines done; all of lines 1..{(first_gap or len(order)+1) - 1} done; furthest line done {max(idx) if idx else 0}")
