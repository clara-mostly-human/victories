# python3 shots.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes, comma separated]: ranged shots both ways,
# the named opponents against everyone else. Read only. From the events in our observations (only what we saw).
# led = aimed at a tile other than the one the target stood on when the shot was fired; bounced = came off a wall first;
# stuck = the target could not step on the tick before the hit (stunned, recovering, slowed or move on cooldown).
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
    g = ("named" if opp in OPP else "others")
    T[g]["games"] += 1; T[g]["wins"] += res == "win"
    shots = {}   # projectile id -> dict
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; me = s["id"]; e = m["enemies"]; prev = obs.get(t - 1)
        hit_by = {}
        for ev in m.get("events", []):
            k = ev["kind"]
            if k == "projectile_spawn" and ev.get("attack") == "ranged":
                mine = ev["owner"] == me
                # where the target stood when it was fired (as seen the tick before, else now)
                src = prev or m
                tp = (src["enemies"][0]["pos"] if src["enemies"] else None) if mine else src["self"]["pos"]
                shots[ev["projectile"]] = dict(mine=mine, t=t, led=(tp is not None and list(ev["target"]) != list(tp)), seen=tp is not None,
                                               dist=cheb(ev["pos"], tp) if tp is not None else None, bounced=False)
                who = "we" if mine else "they"
                T[g][who + " shots"] += 1; T[g][who + " led"] += shots[ev["projectile"]]["led"]
            elif k == "projectile_bounce" and ev["projectile"] in shots: shots[ev["projectile"]]["bounced"] = True
            elif k == "projectile_end" and ev.get("reason") == "hit" and ev["projectile"] in shots: hit_by[shots[ev["projectile"]]["mine"]] = shots[ev["projectile"]]
        for ev in m.get("events", []):
            if ev["kind"] != "hit" or ev.get("attack") != "ranged": continue
            mine = ev["attacker"] == me; who = "we" if mine else "they"
            sh = hit_by.get(mine)
            T[g][who + " hits"] += 1; T[g][who + " dmg"] += ev["damage"]
            if sh:
                T[g][who + " hits led"] += sh["led"]; T[g][who + " hits bounced"] += sh["bounced"]
                T[g][who + " flight"] += t - sh["t"]; T[g][who + " hits known"] += 1
                if sh["dist"] is not None: T[g][who + " hitdist"] += sh["dist"]; T[g][who + " hitdist n"] += 1
            if not mine and prev:
                p = prev["self"]
                stuck = p["state"] != "idle" or p["slow_ticks_left"] > 0 or p["cooldowns"].get("move", 0) > 0
                T[g]["we stuck when hit"] += stuck
                T[g]["we stunned when hit"] += p["state"] == "stunned"
                T[g]["we slowed when hit"] += p["slow_ticks_left"] > 0 and p["state"] == "idle"
                T[g]["we recovering when hit"] += p["state"] == "recovering"
            if mine and prev and prev["enemies"]:
                q = prev["enemies"][0]
                T[g]["they stuck when hit"] += q["state"] != "idle" or q["slow_ticks_left"] > 0
                T[g]["they hits seen"] += 1
for g in ("named", "others"):
    c = T[g]; n = max(c["games"], 1)
    if not c["games"]: continue
    print(f"{g}: {c['games']} games, {c['wins']}-{c['games'] - c['wins']}")
    for who in ("we", "they"):
        s = max(c[who + " shots"], 1); hk = max(c[who + " hits known"], 1)
        print(f"   {who}: {c[who + ' shots'] / n:.1f} shots a game, {100 * c[who + ' hits'] / s:.0f}% hit, {c[who + ' dmg'] / n:.0f} hp a game; led {100 * c[who + ' led'] / s:.0f}% of shots; of the hits led {100 * c[who + ' hits led'] / hk:.0f}%, bounced {100 * c[who + ' hits bounced'] / hk:.0f}%, mean flight {c[who + ' flight'] / hk:.1f} ticks, fired from {c[who + ' hitdist'] / max(c[who + ' hitdist n'], 1):.1f} tiles")
    hh = max(c["they hits"], 1)
    print(f"   when their shot hits us we could not step: {100 * c['we stuck when hit'] / hh:.0f}% (stunned {100 * c['we stunned when hit'] / hh:.0f}%, slowed {100 * c['we slowed when hit'] / hh:.0f}%, recovering {100 * c['we recovering when hit'] / hh:.0f}%); when ours hits them they were stunned, slowed or recovering: {100 * c['they stuck when hit'] / max(c['they hits seen'], 1):.0f}%")
