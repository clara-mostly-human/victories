"""slim.py OUT.jsonl.gz ANSWERS.jsonl.gz...: solved positions made small for the network lessons, one file for many. Same fields and meaning,
only the 5-tick answers, and of the turns of one kind (same step or dash, same attack) that stand on the same lists only the first two, besides
every turn in the exact mix. Indices are renumbered. Positions without a 5-tick answer are left out. Pure Python, about 2,000 positions in 20 s."""
import gzip, json, sys
n = out = 0
with gzip.open(sys.argv[1], "wt", compresslevel=9) as o:
    for f in sys.argv[2:]:
        for l in gzip.open(f, "rt"):
            d = json.loads(l); a = d["answers"].get("5"); n += 1
            if not a or a.get("worth") is None: continue
            r = {k: d[k] for k in ("game", "tick", "us", "distance", "sight", "state", "real") if k in d}; b = {"worth": a["worth"]}
            for s in ("us", "them"):
                T = d[f"turns_{s}"]; lists = {}
                for k in (f"ties_{s}", f"within_{s}", f"gives_{s}"):
                    q = a.get(k)
                    if q is None: continue
                    for h, v in (q.items() if isinstance(q, dict) else [(None, q)]):
                        if isinstance(v, list) and all(isinstance(i, int) for i in v): lists[k, h] = set(v)
                mix = [i for i, p in a[s] if isinstance(i, int)]; have = {}; keep = set(mix)
                for i, t in enumerate(T):
                    k = (t[0], t[1], t[2], tuple(i in v for v in lists.values())); have[k] = have.get(k, 0) + 1
                    if have[k] <= 2: keep.add(i)
                keep = sorted(keep); at = {i: j for j, i in enumerate(keep)}; r[f"turns_{s}"] = [T[i] for i in keep]; b[s] = [[at[i] if isinstance(i, int) else i, p] for i, p in a[s]]
                for k in (f"ties_{s}", f"within_{s}", f"gives_{s}"):
                    q = a.get(k)
                    if q is None: continue
                    small = lambda v: [at[i] for i in v if i in at] if isinstance(v, list) and all(isinstance(i, int) for i in v) else v
                    b[k] = {h: small(v) for h, v in q.items()} if isinstance(q, dict) else small(q)
            r["answers"] = {"5": b}; o.write(json.dumps(r, separators=(",", ":")) + "\n"); out += 1
print(f"{n} positions read, {out} with a 5-tick answer written to {sys.argv[1]}")
