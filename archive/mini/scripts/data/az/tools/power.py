# python3 power.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes, comma separated]: what a power pad is
# worth to us and to them, the named opponents against everyone else, by map. Read only.
# For our powered ticks: is the opponent in sight, how far is it, hp it loses. For theirs (as far as seen): hp we lose.
import gzip, json, sys, glob, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rels = tuple((sys.argv[4] if len(sys.argv) > 4 else "").split(","))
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
    if res not in ("win", "loss") or st is None: continue
    d = dict(mypow=0, seen=0, dist=0, dealt=0, plain_ticks=0, plain_seen=0, plain_dealt=0, plain_dist=0, thpow=0, taken=0, plain_taken=0, thticks=0, n=0)
    prev = None; ehp = None; them_until = -1
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; e = m["enemies"]; d["n"] += 1
        mine = bool(s["buffs"].get("power"))
        if e and e[0]["buffs"].get("power"): them_until = t + e[0]["buffs"]["power"]
        theirs = t <= them_until
        if theirs: d["thticks"] += 1
        if prev is not None and s["hp"] < prev: d["taken" if t - 1 <= them_until else "plain_taken"] += prev - s["hp"]
        prev = s["hp"]
        k = "" if mine else "plain_"
        if mine: d["mypow"] += 1
        else: d["plain_ticks"] += 1
        if e:
            dist = max(abs(e[0]["pos"][0] - s["pos"][0]), abs(e[0]["pos"][1] - s["pos"][1]))
            d["seen" if mine else "plain_seen"] += 1; d[k + "dist"] += dist
            if ehp is not None and e[0]["hp"] < ehp: d[k + "dealt"] += ehp - e[0]["hp"]
            ehp = e[0]["hp"]
    me = [x for x in st["fighters"] if x["id"] == myid][0]; th = [x for x in st["fighters"] if x["id"] != myid][0]
    d.update(res=res, map=mp, grp=opp in OPP, mypads=me["pickups"].get("power", 0), thpads=th["pickups"].get("power", 0))
    rows.append(d)
def show(name, sel):
    n = len(sel)
    if not n: return
    S = lambda k: sum(r[k] for r in sel)
    print(f"{name}: {n} games")
    print(f"   our pads {S('mypads') / n:.2f} a game; while we are powered: opponent in sight {100 * S('seen') / max(S('mypow'), 1):.0f}% of ticks (unpowered {100 * S('plain_seen') / max(S('plain_ticks'), 1):.0f}%), mean distance when seen {S('dist') / max(S('seen'), 1):.1f} (unpowered {S('plain_dist') / max(S('plain_seen'), 1):.1f}), hp they lose {S('dealt') / max(S('mypads'), 1):.1f} a pad, {100 * S('dealt') / max(S('mypow'), 1):.1f} per 100 powered ticks (unpowered {100 * S('plain_dealt') / max(S('plain_ticks'), 1):.1f})")
    print(f"   their pads {S('thpads') / n:.2f} a game; hp we lose while they are powered {S('taken') / max(S('thpads'), 1):.1f} a pad, {100 * S('taken') / max(S('thticks'), 1):.1f} per 100 of their powered ticks seen (otherwise {100 * S('plain_taken') / max(S('n') - S('thticks'), 1):.1f})")
for mp in sorted(set(r["map"] for r in rows)) + ["ALL"]:
    sel = [r for r in rows if mp in (r["map"], "ALL")]
    print(f"== {mp}")
    show("  named opponents", [r for r in sel if r["grp"]])
    show("  everyone else", [r for r in sel if not r["grp"]])
