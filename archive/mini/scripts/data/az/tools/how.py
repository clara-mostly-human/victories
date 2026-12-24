import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]; mapname = sys.argv[3]
TOP = set(sys.argv[4].split(",")) if len(sys.argv) > 4 else None
rows = []
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    opp = mp = res = None; obs = {}; st = None
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": opp = m["opponent"]["name"]; mp = m["map_name"]; myid = m["bot_id"]
        elif ty == "end": res = m["result"]; st = m.get("stats")
        elif ty == "observation": obs[m["tick"]] = m
    if res is None or mp != mapname or (TOP and opp not in TOP): continue
    them_until = -1; lost = collections.Counter(); dealt = collections.Counter(); prev = None; eprev = None
    my_until = -1
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; e = m["enemies"]
        if e and e[0]["buffs"].get("power"): them_until = t + e[0]["buffs"]["power"]
        if s["buffs"].get("power"): my_until = t + s["buffs"]["power"]
        if prev is not None and s["hp"] < prev["hp"]:
            d = prev["hp"] - s["hp"]
            k = []
            if prev["state"] == "stunned" or s["state"] == "stunned": k.append("stun")
            if t - 1 <= them_until: k.append("pow")
            lost["+".join(k) or "plain"] += d
            if prev["slow_ticks_left"] > 0: lost["(slowed)"] += d
        if e and eprev is not None and e[0]["hp"] < eprev[0]:
            d = eprev[0] - e[0]["hp"]
            k = []
            if eprev[1] == "stunned" or e[0]["state"] == "stunned": k.append("stun")
            if t - 1 <= my_until: k.append("pow")
            dealt["+".join(k) or "plain"] += d
        prev = s
        if e: eprev = (e[0]["hp"], e[0]["state"])
    me = [x for x in st["fighters"] if x["id"] == myid][0]; th = [x for x in st["fighters"] if x["id"] != myid][0]
    rows.append((res, opp, st["ticks"], lost, dealt, me, th))
def show(name, sel):
    if not sel: return
    n = len(sel)
    L = collections.Counter(); D = collections.Counter()
    for r in sel: L.update(r[3]); D.update(r[4])
    tl = sum(v for k, v in L.items() if k != "(slowed)"); td = sum(D.values())
    print(f"{name}: {n} games, {sum(r[2] for r in sel)/n:.0f} ticks")
    print("   hp we lose a game:  " + ", ".join(f"{k} {L[k]/n:.0f}" for k in ("plain", "stun", "pow", "stun+pow")) + f" | total {tl/n:.0f}; of it while slowed {L['(slowed)']/n:.0f}")
    print("   hp they lose (seen): " + ", ".join(f"{k} {D[k]/n:.0f}" for k in ("plain", "stun", "pow", "stun+pow")) + f" | total {td/n:.0f}")
    a = lambda side, k: sum(r[side][k] for r in sel) / n
    print(f"   slams made: we {a(5,'wall_slams'):.2f} they {a(6,'wall_slams'):.2f}; power pads we {sum(r[5]['pickups']['power'] for r in sel)/n:.2f} they {sum(r[6]['pickups']['power'] for r in sel)/n:.2f}; dashes we {a(5,'dashes'):.1f} they {a(6,'dashes'):.1f}; repulsor uses we {sum(r[5]['weapons']['repulsor']['uses'] for r in sel)/n:.1f} hit {100*sum(r[5]['weapons']['repulsor']['hits'] for r in sel)/max(sum(r[5]['weapons']['repulsor']['uses'] for r in sel),1):.0f}% they {sum(r[6]['weapons']['repulsor']['uses'] for r in sel)/n:.1f} hit {100*sum(r[6]['weapons']['repulsor']['hits'] for r in sel)/max(sum(r[6]['weapons']['repulsor']['uses'] for r in sel),1):.0f}%")
    print(f"   ranged: we {sum(r[5]['weapons']['ranged']['uses'] for r in sel)/n:.1f} uses {100*sum(r[5]['weapons']['ranged']['hits'] for r in sel)/max(sum(r[5]['weapons']['ranged']['uses'] for r in sel),1):.0f}% hit; they {sum(r[6]['weapons']['ranged']['uses'] for r in sel)/n:.1f} uses {100*sum(r[6]['weapons']['ranged']['hits'] for r in sel)/max(sum(r[6]['weapons']['ranged']['uses'] for r in sel),1):.0f}% hit; frost: we {sum(r[5]['weapons']['frostburst']['uses'] for r in sel)/n:.1f} uses {100*sum(r[5]['weapons']['frostburst']['hits'] for r in sel)/max(sum(r[5]['weapons']['frostburst']['uses'] for r in sel),1):.0f}% hit; they {sum(r[6]['weapons']['frostburst']['uses'] for r in sel)/n:.1f} uses {100*sum(r[6]['weapons']['frostburst']['hits'] for r in sel)/max(sum(r[6]['weapons']['frostburst']['uses'] for r in sel),1):.0f}% hit")
show(f"{mapname} wins", [r for r in rows if r[0] == "win"])
show(f"{mapname} losses", [r for r in rows if r[0] == "loss"])
for o in sorted(set(r[1] for r in rows)):
    show(f"  vs {o}", [r for r in rows if r[1] == o])
