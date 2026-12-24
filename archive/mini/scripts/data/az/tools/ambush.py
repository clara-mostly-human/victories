# ambush.py <bot> <label>: for the wall slams we take within 3 ticks of the opponent coming into
# sight: how long it had been hidden before, how far it was when last seen, how far when it
# reappeared, and what we did on the hidden ticks before (steps, idle), were we next to a wall.
import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
out = collections.defaultdict(lambda: collections.Counter()); games = collections.Counter()
def cheb(a, b): return max(abs(a[0] - b[0]), abs(a[1] - b[1]))
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    mp = res = None; obs = {}; grid = None
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": mp = m["map_name"]; grid = m["map"]
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = m
    if res is None: continue
    games[mp] += 1
    def wall(p): return p[0] < 0 or p[1] < 0 or p[1] >= len(grid) or p[0] >= len(grid[0]) or grid[p[1]][p[0]] == "#"
    def by_wall(p): return any(wall([p[0] + dx, p[1] + dy]) for dx in (-1, 0, 1) for dy in (-1, 0, 1) if dx or dy)
    def wall_within(p, r): return any(wall([p[0] + dx, p[1] + dy]) for dx in range(-r, r + 1) for dy in range(-r, r + 1) if dx or dy)
    ts = sorted(obs)
    for t in ts:
        m = obs[t]; p = obs.get(t - 1)
        if not (p and m["self"]["state"] == "stunned" and p["self"]["state"] != "stunned"): continue
        # ticks in sight up to t-1
        run = 0; k = t - 1
        while k in obs and obs[k]["enemies"]: run += 1; k -= 1
        o = out[mp]
        o[("all", "")] += 1
        if run > 3 or run == 0:
            o[("class", "in sight 4+ ticks" if run > 3 else "never seen")] += 1; continue
        o[("class", "out of hiding (seen 1-3 ticks)")] += 1
        # k is now the last hidden tick; length of the hidden spell
        hid = 0; j = k
        while j in obs and not obs[j]["enemies"]: hid += 1; j -= 1
        o[("hidden for", "1-3" if hid <= 3 else ("4-10" if hid <= 10 else "11+"))] += 1
        if j in obs and obs[j]["enemies"]:
            o[("last seen at", min(cheb(obs[j]["enemies"][0]["pos"], obs[j]["self"]["pos"]), 9))] += 1
        first = obs[k + 1]
        o[("reappeared at", min(cheb(first["enemies"][0]["pos"], first["self"]["pos"]), 9))] += 1
        o[("we could step when it reappeared", first["self"]["state"] == "idle" and first["self"]["cooldowns"].get("move", 0) == 0)] += 1
        o[("our dash ready when it reappeared", first["self"]["cooldowns"].get("dash", 0) == 0)] += 1
        o[("we stood next to a wall when it reappeared", by_wall(first["self"]["pos"]))] += 1
        o[("a wall within 3 of us when it reappeared", wall_within(first["self"]["pos"], 3))] += 1
        moved = sum(1 for q in range(j + 1, k + 1) if q + 1 in obs and obs[q + 1]["self"]["pos"] != obs[q]["self"]["pos"])
        o[("we moved on hidden ticks", "none" if moved == 0 else ("some"))] += 1
        if j in obs and obs[j]["enemies"]:
            d0 = cheb(obs[j]["enemies"][0]["pos"], obs[j]["self"]["pos"]); d1 = cheb(first["enemies"][0]["pos"], first["self"]["pos"])
            o[("distance closed while hidden", "closed" if d1 < d0 else ("same" if d1 == d0 else "opened"))] += 1
            # who closed: our movement toward its last seen position?
            dm = cheb(first["self"]["pos"], obs[j]["enemies"][0]["pos"])
            o[("we walked toward where it was", dm < d0)] += 1
for mp in sorted(out):
    o = out[mp]; n = o[("all", "")]
    print(f"\n{mp}: {games[mp]} games, {n} slams taken ({n/games[mp]:.2f} a game)")
    keys = collections.OrderedDict()
    for k in o:
        if k[0] != "all": keys.setdefault(k[0], []).append(k)
    for name, ks in keys.items():
        tot = sum(o[k] for k in ks)
        print(f"   {name}: " + ", ".join(f"{k[1]}: {o[k]} ({100*o[k]/max(tot,1):.0f}%)" for k in sorted(ks, key=lambda k: str(k[1]))))
