# python3 slow.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes]: frost areas as a slow (an area slows the other
# fighter while it stands inside, from the tick after the cast until it explodes) and the shots fired at a slowed
# target, both ways, the named opponents against everyone else. Read only; the opponent's side only while in sight.
import gzip, json, sys, glob, os, collections
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rels = tuple((sys.argv[4] if len(sys.argv) > 4 else "").split(","))
T = collections.defaultdict(collections.Counter)
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(rels): continue
    opp = res = None; obs = {}
    for line in lines[1:]:
        if not line: continue
        try: r = json.loads(line)
        except Exception: continue
        m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": opp = m["opponent"]["name"]
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = m
    if res not in ("win", "loss"): continue
    c = T["named" if opp in OPP else "others"]
    c["games"] += 1; c["wins"] += res == "win"
    shots = {}
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; me = s["id"]; e = m["enemies"]; prev = obs.get(t - 1)
        c["we slowed ticks"] += s["slow_ticks_left"] > 0
        if e: c["seen"] += 1; c["they slowed ticks"] += e[0]["slow_ticks_left"] > 0
        if prev and s["slow_ticks_left"] > 0 and prev["self"]["slow_ticks_left"] == 0: c["we slowed times"] += 1
        if prev and e and prev["enemies"] and e[0]["slow_ticks_left"] > 0 and prev["enemies"][0]["slow_ticks_left"] == 0: c["they slowed times"] += 1
        for ev in m.get("events", []):
            k = ev["kind"]
            if k == "attack" and ev.get("attack") == "frostburst" or k == "area_spawn":
                c[("we" if ev.get("owner", ev.get("fighter")) == me else "they") + " frost casts"] += 1
            if k == "projectile_spawn" and ev.get("attack") == "ranged" and prev:
                mine = ev["owner"] == me
                if mine:
                    if not prev["enemies"]: continue
                    slowed = prev["enemies"][0]["slow_ticks_left"] > 0 or (e and e[0]["slow_ticks_left"] > 0)
                else: slowed = prev["self"]["slow_ticks_left"] > 0 or s["slow_ticks_left"] > 0
                who = "we" if mine else "they"
                c[who + " shots"] += 1; c[who + " shots at slowed"] += bool(slowed)
                shots[ev["projectile"]] = (who, bool(slowed))
            elif k == "projectile_end" and ev.get("reason") == "hit" and ev["projectile"] in shots:
                who, slowed = shots[ev["projectile"]]
                c[who + " hits"] += 1; c[who + " hits at slowed"] += slowed
            elif k == "hit" and ev.get("attack") == "frostburst":
                c[("we" if ev["attacker"] == me else "they") + " frost hits"] += 1
for g in ("named", "others"):
    c = T[g]; n = max(c["games"], 1)
    if not c["games"]: continue
    print(f"{g}: {c['games']} games, {c['wins']}-{c['games'] - c['wins']}")
    print(f"   we are slowed {c['we slowed times'] / n:.1f} times a game for {c['we slowed ticks'] / n:.1f} ticks; they (in sight) {c['they slowed times'] / n:.1f} times for {c['they slowed ticks'] / n:.1f} ticks")
    for who, other in (("they", "we"), ("we", "they")):
        s = max(c[who + " shots at slowed"], 1); rest = max(c[who + " shots"] - c[who + " shots at slowed"], 1)
        print(f"   {who} fire {c[who + ' shots at slowed'] / n:.1f} shots a game at a slowed target, {100 * c[who + ' hits at slowed'] / s:.0f}% hit ({c[who + ' hits at slowed'] / n:.1f} hits a game); at a target not slowed {(c[who + ' shots'] - c[who + ' shots at slowed']) / n:.1f} shots, {100 * (c[who + ' hits'] - c[who + ' hits at slowed']) / rest:.0f}% hit; frost blasts that hit: {c[who + ' frost hits'] / n:.2f} a game")
