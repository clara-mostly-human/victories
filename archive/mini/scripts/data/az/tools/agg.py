import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
G = []
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try:
        lines = gzip.open(f, "rt").read().split("\n")
    except Exception as e:
        continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    end = None; opp = None; myid = None
    for line in lines[1:6]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if isinstance(m, dict) and m.get("type") == "hello":
            opp = m["opponent"]["name"]; myid = m["bot_id"]
    for line in reversed(lines[-6:]):
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if isinstance(m, dict) and m.get("type") == "end": end = m; break
    if not end or not end.get("stats"): continue
    st = end["stats"]
    me = [x for x in st["fighters"] if x["id"] == myid][0]
    th = [x for x in st["fighters"] if x["id"] != myid][0]
    G.append(dict(f=os.path.basename(f), map=st["map"], res=end["result"], ticks=st["ticks"], opp=opp, me=me, th=th, release=h.get("release")))
print(len(G), "games", collections.Counter(g["release"] for g in G))
def rate(gs):
    w = sum(g["res"] == "win" for g in gs); l = sum(g["res"] == "loss" for g in gs); d = len(gs) - w - l
    return f"{w}-{l}-{d} ({100*(w+0.5*d)/max(len(gs),1):.0f}%)"
def avg(gs, fn): return sum(fn(g) for g in gs) / max(len(gs), 1)
for mp in sorted(set(g["map"] for g in G)):
    gs = [g for g in G if g["map"] == mp]
    print(f"\n{mp}: {rate(gs)}, {avg(gs, lambda g: g['ticks']):.0f} ticks")
    for name, sel in (("all", gs), ("wins", [g for g in gs if g["res"] == "win"]), ("losses", [g for g in gs if g["res"] == "loss"])):
        if not sel: continue
        def src(side, k): return avg(sel, lambda g: g[side]["dealt_by_source"].get(k, 0))
        print(f"  {name:7} n={len(sel):3} ticks {avg(sel, lambda g: g['ticks']):.0f} | power pads me {avg(sel, lambda g: g['me']['pickups']['power']):.2f} them {avg(sel, lambda g: g['th']['pickups']['power']):.2f} | health pads me {avg(sel, lambda g: g['me']['pickups']['health']):.2f} them {avg(sel, lambda g: g['th']['pickups']['health']):.2f}")
        print(f"          dealt  me: " + " ".join(f"{k} {src('me', k):.0f}" for k in ("ranged", "frostburst", "repulsor", "wall_slam")) + f" | total {avg(sel, lambda g: g['me']['damage_dealt']):.0f}")
        print(f"          dealt them: " + " ".join(f"{k} {src('th', k):.0f}" for k in ("ranged", "frostburst", "repulsor", "wall_slam")) + f" | total {avg(sel, lambda g: g['th']['damage_dealt']):.0f}")
        def acc(side, w):
            u = sum(g[side]["weapons"].get(w, {}).get("uses", 0) for g in sel); h = sum(g[side]["weapons"].get(w, {}).get("hits", 0) for g in sel)
            return f"{w} {u/max(len(sel),1):.1f} uses {100*h/max(u,1):.0f}% hit"
        print(f"          me:   " + ", ".join(acc("me", w) for w in ("ranged", "frostburst", "repulsor")) + f", slams made {avg(sel, lambda g: g['me']['wall_slams']):.2f}, stunned {avg(sel, lambda g: g['me']['stunned']):.2f}, zone ticks {avg(sel, lambda g: g['me']['zone_ticks']):.1f}")
        print(f"          them: " + ", ".join(acc("th", w) for w in ("ranged", "frostburst", "repulsor")) + f", slams made {avg(sel, lambda g: g['th']['wall_slams']):.2f}, stunned {avg(sel, lambda g: g['th']['stunned']):.2f}, zone ticks {avg(sel, lambda g: g['th']['zone_ticks']):.1f}")
    # by power-pad balance
    for name, fn in (("we took more power pads", lambda g: g["me"]["pickups"]["power"] > g["th"]["pickups"]["power"]), ("equal", lambda g: g["me"]["pickups"]["power"] == g["th"]["pickups"]["power"]), ("they took more", lambda g: g["me"]["pickups"]["power"] < g["th"]["pickups"]["power"])):
        sel = [g for g in gs if fn(g)]
        print(f"  {name:24} {rate(sel)}")
    print("  losses:", ", ".join(f"{g['opp']} t{g['ticks']} pw {g['me']['pickups']['power']}/{g['th']['pickups']['power']}" for g in gs if g["res"] == "loss"))
