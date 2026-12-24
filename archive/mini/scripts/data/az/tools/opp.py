import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
R = collections.defaultdict(lambda: collections.Counter())
M = collections.defaultdict(lambda: collections.Counter())
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    opp = mp = res = None
    for line in lines[1:4] + lines[-4:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        if m.get("type") == "hello": opp = m["opponent"]["name"]; mp = m["map_name"]
        if m.get("type") == "end": res = m["result"]
    if res is None: continue
    R[opp][res] += 1; M[(opp, mp)][res] += 1
tot = collections.Counter()
for o, c in sorted(R.items(), key=lambda kv: -(kv[1]["loss"] + 0.5 * kv[1]["draw"])):
    n = sum(c.values()); tot.update(c)
    per = " ".join(f"{mp[:3]} {M[(o, mp)]['win']}-{M[(o, mp)]['loss']}-{M[(o, mp)]['draw']}" for mp in ("arena-21", "columns-21", "pillars-21"))
    print(f"{o:28} {c['win']:3}-{c['loss']:2}-{c['draw']:1}  {100*(c['win']+0.5*c['draw'])/n:4.0f}%   {per}")
print(tot)
