# python3 padrace.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes, comma separated]: every power pad
# taken, the named opponents against everyone else, by map. Read only.
# A pad is taken when its ready_in jumps up; the taker is whoever stands on it (we, else they).
# "at spawn" = taken within 2 ticks of becoming ready (the taker was waiting on or beside it).
import gzip, json, sys, glob, os, collections
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rels = tuple((sys.argv[4] if len(sys.argv) > 4 else "").split(","))
cheb = lambda a, b: max(abs(a[0] - b[0]), abs(a[1] - b[1]))
ev = []; games = collections.Counter()
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(rels): continue
    opp = mp = res = None; obs = {}
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": opp = m["opponent"]["name"]; mp = m["map_name"]
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = m
    if res not in ("win", "loss"): continue
    grp = opp in OPP; games[(mp, grp)] += 1
    last = {}; ready_since = {}; epos = None; eseen = -99
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; e = m["enemies"]
        for p in m.get("pickups", []):
            if p["kind"] != "power": continue
            i = p["id"]; r = p["ready_in"]
            if r == 0 and last.get(i, 1) != 0: ready_since[i] = t
            if i in last and r > last[i] + 50:
                we = tuple(s["pos"]) == tuple(p["pos"])
                prev = obs.get(t - 1) or m
                waited = t - ready_since.get(i, t) if last[i] == 0 else 0
                pe = prev["enemies"]
                ev.append(dict(map=mp, grp=grp, we=we, tick=t, waited=waited, res=res,
                               mydist=cheb(prev["self"]["pos"], p["pos"]),
                               thdist=cheb(pe[0]["pos"], p["pos"]) if pe else None,
                               mydash=prev["self"]["cooldowns"].get("dash", 0) == 0, myrep=prev["self"]["cooldowns"].get("repulsor", 0) == 0))
            last[i] = r
def show(name, sel, n):
    if not sel or not n: return
    for who, w in (("we take", True), ("they take", False)):
        g = [x for x in sel if x["we"] == w]
        if not g: continue
        sp = [x for x in g if x["waited"] <= 2]
        line = f"{name} ({n} games) {who}: {len(g) / n:.2f} a game; at spawn {len(sp) / n:.2f}, later {(len(g) - len(sp)) / n:.2f}; by tick 0-99 {sum(x['tick'] < 100 for x in g) / n:.2f}, 100-299 {sum(100 <= x['tick'] < 300 for x in g) / n:.2f}, 300+ {sum(x['tick'] >= 300 for x in g) / n:.2f}"
        if not w:
            near = [x for x in sp if x["mydist"] <= 3]
            line += f"; of their at-spawn pads we were within 3 tiles for {len(near)} of {len(sp)}, with dash or repulsor ready in {sum(x['mydash'] or x['myrep'] for x in near)}, both in {sum(x['mydash'] and x['myrep'] for x in near)}; our mean distance {sum(x['mydist'] for x in sp) / max(len(sp), 1):.1f}"
        else:
            k = [x for x in sp if x["thdist"] is not None]
            line += f"; at our at-spawn pads they were within 3 tiles for {sum(x['thdist'] <= 3 for x in k)} of {len(sp)} (hidden {len(sp) - len(k)}), their mean distance when seen {sum(x['thdist'] for x in k) / max(len(k), 1):.1f}"
        print(line)
for mp in sorted(set(x["map"] for x in ev)):
    print(f"== {mp}")
    show("  named", [x for x in ev if x["map"] == mp and x["grp"]], games[(mp, True)])
    show("  others", [x for x in ev if x["map"] == mp and not x["grp"]], games[(mp, False)])
