# python3 clock.py <bot> [day-glob] [release-prefix]: how much of the match clock the bot and its
# opponents use, by map, from the end-of-match stats (server-side timing). Read only.
import gzip, json, sys, glob, collections, os, statistics
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-22"; relp = sys.argv[3] if len(sys.argv) > 3 else ""
G = collections.defaultdict(list); O = collections.defaultdict(list)
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(relp): continue
    end = None; hidden = 0; n = 0
    for line in lines[1:]:
        if '"observation"' in line[:80]:
            n += 1
            if '"enemies":[]' in line: hidden += 1
        elif '"type":"end"' in line[:120]: end = json.loads(line)["msg"]
    if not end or not end.get("stats"): continue
    st = end["stats"]
    for x in st["fighters"]:
        t = x["timing"]; row = dict(ticks=st["ticks"], mean=t["mean_ms"], p95=t["p95_ms"], mx=t["max_ms"], left=t["budget_ms_left"], near=t["near_limit"], hidden=hidden, res=end["result"], name=x["name"])
        (G if x["name"] == bot else O)[st["map"]].append(row)
med = statistics.median
for mp in sorted(G):
    g = G[mp]; o = O[mp]
    print(f"{mp}: {len(g)} games, median {med(r['ticks'] for r in g):.0f} ticks, hidden {100 * sum(r['hidden'] for r in g) / sum(r['ticks'] for r in g):.0f}% of ticks")
    print(f"   {bot}: reply mean {statistics.mean(r['mean'] for r in g):.0f} ms, p95 {med(r['p95'] for r in g):.0f}, max {max(r['mx'] for r in g)}; clock left at the end: median {med(r['left'] for r in g) / 1000:.0f} s, least {min(r['left'] for r in g) / 1000:.0f} s; games reaching tick 590: {sum(r['ticks'] >= 590 for r in g)}; near-limit replies {sum(r['near'] for r in g)}")
    print(f"   opponents: reply mean {statistics.mean(r['mean'] for r in o):.0f} ms; clock left median {med(r['left'] for r in o) / 1000:.0f} s")
    long = [r for r in g if r["ticks"] >= 550]
    if long: print(f"   our games of 550+ ticks ({len(long)}): clock left median {med(r['left'] for r in long) / 1000:.0f} s, least {min(r['left'] for r in long) / 1000:.0f} s")
top = collections.defaultdict(list)
for mp in O:
    for r in O[mp]: top[r["name"]].append(r)
print("opponents by reply time (5+ games): name, games, reply mean ms, clock left median s, our record")
for name, rs in sorted(top.items(), key=lambda kv: -statistics.mean(r["mean"] for r in kv[1])):
    if len(rs) < 5: continue
    w = sum(r["res"] == "win" for r in rs); l = sum(r["res"] == "loss" for r in rs)
    print(f"   {name:24} {len(rs):3}  {statistics.mean(r['mean'] for r in rs):4.0f}  {med(r['left'] for r in rs) / 1000:4.0f}   {w}-{l}")
