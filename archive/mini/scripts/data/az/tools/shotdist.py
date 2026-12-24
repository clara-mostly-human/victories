# python3 shotdist.py <bot> <opp1,opp2,...> [day-glob] [release-prefixes]: ranged shots by the distance they were fired
# from and by whether the target could step on the tick they were fired, the named opponents against everyone else.
# Read only. From the events in our observations (only shots whose target we saw).
import gzip, json, sys, glob, os, collections
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rels = tuple((sys.argv[4] if len(sys.argv) > 4 else "").split(","))
cheb = lambda a, b: max(abs(a[0] - b[0]), abs(a[1] - b[1]))
T = collections.defaultdict(collections.Counter)
def bucket(d): return "1" if d <= 1 else "2" if d == 2 else "3" if d == 3 else "4-5" if d <= 5 else "6+"
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(rels): continue
    opp = res = None; obs = {}
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": opp = m["opponent"]["name"]
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = m
    if res not in ("win", "loss"): continue
    g = "named" if opp in OPP else "others"
    T[g]["games"] += 1
    shots = {}
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; me = s["id"]; prev = obs.get(t - 1)
        for ev in m.get("events", []):
            k = ev["kind"]
            if k == "projectile_spawn" and ev.get("attack") == "ranged":
                mine = ev["owner"] == me; src = prev or m
                if mine:
                    if not src["enemies"]: continue
                    q = src["enemies"][0]; tp = q["pos"]; stuck = q["state"] != "idle" or q["slow_ticks_left"] > 0
                    can = None
                else:
                    p = src["self"]; tp = p["pos"]
                    stuck = p["state"] != "idle" or p["slow_ticks_left"] > 0 or p["cooldowns"].get("move", 0) > 0
                who = "we" if mine else "they"
                key = (g, who, bucket(cheb(ev["pos"], tp)))
                T[key]["shots"] += 1; T[key]["stuck"] += stuck; T[key]["led"] += list(ev["target"]) != list(tp)
                shots[ev["projectile"]] = (key, stuck)
            elif k == "projectile_end" and ev.get("reason") == "hit" and ev["projectile"] in shots:
                key, stuck = shots[ev["projectile"]]
                T[key]["hits"] += 1; T[key]["hits stuck"] += stuck
for g in ("named", "others"):
    n = max(T[g]["games"], 1)
    if not T[g]["games"]: continue
    print(f"{g}: {T[g]['games']} games")
    for who in ("we", "they"):
        print(f"   {who} fire:   from tiles | shots a game | hit | target could not step when fired | hit when it could not / could | led")
        for b in ("1", "2", "3", "4-5", "6+"):
            c = T[(g, who, b)]; s = max(c["shots"], 1)
            free = max(c["shots"] - c["stuck"], 1); st = max(c["stuck"], 1)
            print(f"      {b:>4} | {c['shots'] / n:5.1f} | {100 * c['hits'] / s:3.0f}% | {100 * c['stuck'] / s:3.0f}% | {100 * c['hits stuck'] / st:3.0f}% / {100 * (c['hits'] - c['hits stuck']) / free:3.0f}% | {100 * c['led'] / s:3.0f}%")
