# python3 late.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes, comma separated]: the named opponents
# against everyone else, by part of the game. Read only.
# Parts: A ticks 0-199 (before the zone), B 200-379 (zone closing), C 380+ (small zone).
import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rels = tuple((sys.argv[4] if len(sys.argv) > 4 else "").split(","))
def part(t): return 0 if t < 200 else (1 if t < 380 else 2)
rows = []
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(rels): continue
    opp = mp = res = st = myid = None; obs = {}
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": opp = m["opponent"]["name"]; mp = m["map_name"]; myid = m["bot_id"]
        elif ty == "end": res = m["result"]; st = m.get("stats")
        elif ty == "observation": obs[m["tick"]] = m
    if res is None or st is None or res not in ("win", "loss"): continue
    my = [0, 0, 0]; th = [0, 0, 0]; mypad = [0, 0, 0]; thpad = [0, 0, 0]; lead = {}
    prev = None; ehp = None; my_until = them_until = -1; ready = [0, 0, 0]; seen = [0, 0, 0]
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; e = m["enemies"]; p = part(t)
        if prev is not None and s["hp"] < prev: my[p] += prev - s["hp"]
        prev = s["hp"]
        if e:
            seen[p] += 1
            if ehp is not None and e[0]["hp"] < ehp: th[p] += ehp - e[0]["hp"]
            ehp = e[0]["hp"]
            if e[0]["buffs"].get("power"):
                if t > them_until + 1: thpad[p] += 1
                them_until = t + e[0]["buffs"]["power"]
            cd = s["cooldowns"]
            if cd.get("ranged", 0) == 0 and s["state"] == "idle": ready[p] += 1
        if s["buffs"].get("power"):
            if t > my_until + 1: mypad[p] += 1
            my_until = t + s["buffs"]["power"]
        if t in (200, 380, 440) and ehp is not None: lead[t] = s["hp"] - ehp
    rows.append(dict(res=res, opp=opp, map=mp, ticks=st["ticks"], my=my, th=th, mypad=mypad, thpad=thpad, lead=lead, grp=opp in OPP))
def show(name, sel):
    n = len(sel)
    if not n: return
    w = sum(r["res"] == "win" for r in sel)
    print(f"{name}: {n} games, {w}-{n - w} ({100 * w / n:.0f}%), mean length {sum(r['ticks'] for r in sel) / n:.0f} ticks")
    for lo, hi in ((0, 300), (300, 380), (380, 440), (440, 601)):
        g = [r for r in sel if lo <= r["ticks"] < hi]
        if g: print(f"   ended at ticks {lo}-{hi - 1}: {sum(r['res'] == 'win' for r in g)}-{sum(r['res'] == 'loss' for r in g)}")
    for c in (200, 380, 440):
        g = [r for r in sel if c in r["lead"]]
        if not g: continue
        up = [r for r in g if r["lead"][c] >= 10]; dn = [r for r in g if r["lead"][c] <= -10]; ev = [r for r in g if -10 < r["lead"][c] < 10]
        rec = lambda q: f"{sum(r['res'] == 'win' for r in q)}-{sum(r['res'] == 'loss' for r in q)}"
        print(f"   at tick {c} ({len(g)} games, mean lead {sum(r['lead'][c] for r in g) / len(g):+.1f}): ahead by 10+ {rec(up)}, within 10 {rec(ev)}, behind by 10+ {rec(dn)}")
    for res in ("win", "loss"):
        g = [r for r in sel if r["res"] == res]
        if not g: continue
        a = lambda k, i: sum(r[k][i] for r in g) / len(g)
        print(f"   {res:4} ({len(g)}): hp we lose A/B/C {a('my', 0):.0f}/{a('my', 1):.0f}/{a('my', 2):.0f}, they lose {a('th', 0):.0f}/{a('th', 1):.0f}/{a('th', 2):.0f}; power pads we {a('mypad', 0):.2f}/{a('mypad', 1):.2f}/{a('mypad', 2):.2f}, they {a('thpad', 0):.2f}/{a('thpad', 1):.2f}/{a('thpad', 2):.2f}")
for mp in sorted(set(r["map"] for r in rows)) + ["ALL"]:
    sel = [r for r in rows if mp in (r["map"], "ALL")]
    print(f"== {mp}")
    show("  named opponents", [r for r in sel if r["grp"]])
    show("  everyone else", [r for r in sel if not r["grp"]])
