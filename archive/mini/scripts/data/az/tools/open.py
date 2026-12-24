import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
PADS = [(10, 8), (10, 12)]
def dist(p): return min(max(abs(p[0] - a), abs(p[1] - b)) for a, b in PADS)
G = []
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    mp = None; res = None
    g = dict(d={}, ed={}, hid=0, n=0, first=None, hp20=None, acts=collections.Counter(), dash_before=0, shots_before=0, hp={}, fast=0, slowr=0)
    pm = 0
    obs = {}; outs = {}
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": mp = m["map_name"]
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = (r["ts"], m)
        elif r.get("t") == "out" and "tick" in m: outs[m["tick"]] = (r["ts"], m)
    if res is None: continue
    for t in sorted(obs):
        ts, m = obs[t]; s = m["self"]
        b = s["buffs"].get("power", 0)
        if b and g["first"] is None: g["first"] = t - (50 - b)
        if t in (10, 15, 20, 25, 30):
            g["d"][t] = dist(s["pos"]); g["hp"][t] = s["hp"]
            if m["enemies"]: g["ed"][t] = dist(m["enemies"][0]["pos"])
        if t <= 22:
            g["n"] += 1; g["hid"] += (not m["enemies"])
            o = outs.get(t)
            if o:
                a = o[1]
                if "dash" in a: g["dash_before"] += 1
                if "attack" in a: g["shots_before"] += 1
    g["map"] = mp; g["res"] = res
    G.append(g)
def rate(gs):
    w = sum(g["res"] == "win" for g in gs); l = sum(g["res"] == "loss" for g in gs); d = len(gs) - w - l
    return f"{w}-{l}-{d} ({100*(w+0.5*d)/max(len(gs),1):.0f}%)" if gs else "none"
for mp in sorted(set(g["map"] for g in G)):
    gs = [g for g in G if g["map"] == mp]
    print(f"\n{mp}: {len(gs)} games")
    for t in (10, 15, 20, 25, 30):
        c = collections.Counter(min(g["d"].get(t, 99), 6) for g in gs if t in g["d"])
        n = sum(c.values())
        ec = [g["ed"][t] for g in gs if t in g["ed"]]
        print(f"  tick {t}: our distance to the nearest power pad: " + " ".join(f"{k}{'+' if k == 6 else ''}:{100*c[k]/n:.0f}%" for k in sorted(c)) + f" | mean {sum(g['d'][t] for g in gs if t in g['d'])/n:.1f}; theirs when seen ({len(ec)}): mean {sum(ec)/max(len(ec),1):.1f}, on or next to a pad {100*sum(1 for x in ec if x <= 1)/max(len(ec),1):.0f}%; our hp {sum(g['hp'][t] for g in gs if t in g['hp'])/n:.0f}")
    for name, fn in (("on or next to a pad at tick 20", lambda g: g["d"].get(20, 99) <= 1), ("2-3 away", lambda g: 2 <= g["d"].get(20, 99) <= 3), ("4 or more away", lambda g: g["d"].get(20, 99) >= 4)):
        sel = [g for g in gs if fn(g)]
        print(f"  {name:32} {len(sel):3} games ({100*len(sel)/len(gs):.0f}%): {rate(sel)}; first power pad by tick 30 in {100*sum(1 for g in sel if g['first'] is not None and g['first'] <= 30)/max(len(sel),1):.0f}%")
    print(f"  before tick 22: opponent hidden {100*sum(g['hid'] for g in gs)/sum(g['n'] for g in gs):.0f}% of ticks; dashes {sum(g['dash_before'] for g in gs)/len(gs):.2f} a game, attacks {sum(g['shots_before'] for g in gs)/len(gs):.2f} a game")
