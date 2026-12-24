# python3 slamx.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes, comma separated]: wall slams both ways and
# how exposed we stand, the named opponents against everyone else, by map. Read only.
# exposed = we stand next to a wall or the map edge, the opponent is in sight within 4 tiles and its dash is ready.
import gzip, json, sys, glob, os, collections
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rels = tuple((sys.argv[4] if len(sys.argv) > 4 else "").split(","))
cheb = lambda a, b: max(abs(a[0] - b[0]), abs(a[1] - b[1]))
T = collections.defaultdict(collections.Counter)
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(rels): continue
    opp = mp = res = walls = None; obs = {}; W = H = 21
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello":
            opp = m["opponent"]["name"]; mp = m["map_name"]
            rows = m.get("map") or []
            H = len(rows) or 21; W = len(rows[0]) if rows else 21
            walls = set((x, y) for y, row in enumerate(rows) for x, ch in enumerate(row) if ch not in (".", " ", 0, "0"))
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = m
    if res not in ("win", "loss"): continue
    def bywall(p):
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                if dx == 0 and dy == 0: continue
                q = (p[0] + dx, p[1] + dy)
                if q[0] < 0 or q[1] < 0 or q[0] >= W or q[1] >= H or q in walls: return True
        return False
    for g in ((mp, opp in OPP), ("ALL", opp in OPP)):
        c = T[g]; c["games"] += 1; c["wins"] += res == "win"
    run = 0
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; me = s["id"]; e = m["enemies"]; prev = obs.get(t - 1)
        exposed = bool(e) and bywall(s["pos"]) and cheb(s["pos"], e[0]["pos"]) <= 4 and e[0]["dash_cooldown"] == 0 and e[0]["state"] == "idle"
        for g in ((mp, opp in OPP), ("ALL", opp in OPP)):
            c = T[g]
            if e: c["seen"] += 1
            c["exposed"] += exposed
            if e and bywall(e[0]["pos"]) and cheb(s["pos"], e[0]["pos"]) <= 4 and s["cooldowns"].get("dash", 0) == 0 and s["cooldowns"].get("repulsor", 0) == 0 and s["state"] == "idle": c["they exposed"] += 1
            for ev in m.get("events", []):
                if ev["kind"] != "wall_slam": continue
                if ev["target"] == me:
                    c["slams on us"] += 1; c["slam run"] += run
                    c["slam after 3+ exposed ticks"] += run >= 3
                    if prev:
                        p = prev["self"]; c["slam we could step"] += p["state"] == "idle" and p["cooldowns"].get("move", 0) == 0 and p["slow_ticks_left"] == 0
                        if prev["enemies"]: c["slam dist"] += cheb(p["pos"], prev["enemies"][0]["pos"]); c["slam dist n"] += 1
                        edge = any(v in (0, W - 1) for v in (p["pos"][0],)) or p["pos"][1] in (0, H - 1)
                        c["slam on the map edge"] += edge
                else: c["slams by us"] += 1
        run = run + 1 if exposed else 0
print("who | games | slams on us a game | by us | our exposed share of in-sight ticks | slams on us per 100 exposed ticks | theirs exposed to us | of slams on us: after 3+ exposed ticks, we could step, on the map edge, from tiles")
for g in sorted(T, key=lambda k: (k[0], not k[1])):
    c = T[g]; n = c["games"]; sl = max(c["slams on us"], 1)
    print(f"{g[0][:8]:8} {'named ' if g[1] else 'others'} | {n:3} ({c['wins']}-{n - c['wins']}) | {c['slams on us'] / n:.2f} | {c['slams by us'] / n:.2f} | {100 * c['exposed'] / max(c['seen'], 1):.1f}% | {100 * c['slams on us'] / max(c['exposed'], 1):.1f} | {100 * c['they exposed'] / max(c['seen'], 1):.1f}% | {100 * c['slam after 3+ exposed ticks'] / sl:.0f}%, {100 * c['slam we could step'] / sl:.0f}%, {100 * c['slam on the map edge'] / sl:.0f}%, {c['slam dist'] / max(c['slam dist n'], 1):.1f}")
