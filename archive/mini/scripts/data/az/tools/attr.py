import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
A = collections.defaultdict(lambda: collections.defaultdict(float))
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    mp = None; res = None; obs = {}; outs = {}
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": mp = m["map_name"]
        elif ty == "end": res = m["result"]
        elif ty == "observation": obs[m["tick"]] = m
        elif r.get("t") == "out" and "tick" in m: outs[m["tick"]] = m
    if res is None: continue
    a = A[mp]
    ts = sorted(obs)
    last_seen = None; run = 0
    for t in ts:
        m = obs[t]; s = m["self"]; e = m["enemies"]
        vis = bool(e)
        # how long hidden
        if vis: last_seen = t; run = 0
        else: run += 1
        kind = "seen" if vis else ("hidden 1-3" if run <= 3 else ("hidden 4-10" if run <= 10 else "hidden 11+"))
        a[("ticks", kind)] += 1
        if vis:
            d = max(abs(e[0]["pos"][0] - s["pos"][0]), abs(e[0]["pos"][1] - s["pos"][1]))
            a[("seen dist", min(d, 9))] += 1
        nxt = obs.get(t + 1); n2 = obs.get(t + 2)
        if nxt:
            loss = max(s["hp"] - nxt["self"]["hp"], 0)
            a[("loss next", kind)] += loss
            if n2: a[("loss next2", kind)] += max(nxt["self"]["hp"] - n2["self"]["hp"], 0)
            # stunned next tick (slammed) 
            if nxt["self"]["state"] == "stunned" and s["state"] != "stunned": a[("slammed", kind)] += 1
        o = outs.get(t, {})
        act = "idle" if not ("move" in o or "dash" in o or "attack" in o) else ("dash" if "dash" in o else ("attack" if "attack" in o else "move"))
        if s["state"] == "idle": a[("act " + kind, act)] += 1
        # last known distance when hidden
    a[("games", "")] += 1
for mp in sorted(A):
    a = A[mp]
    T = sum(v for k, v in a.items() if k[0] == "ticks")
    L = sum(v for k, v in a.items() if k[0] == "loss next")
    SL = sum(v for k, v in a.items() if k[0] == "slammed")
    print(f"\n{mp}: {a[('games','')]:.0f} games, {T:.0f} ticks, hp lost {L:.0f}, slammed {SL:.0f} times")
    for kind in ("seen", "hidden 1-3", "hidden 4-10", "hidden 11+"):
        t = a[("ticks", kind)]
        acts = {k[1]: v for k, v in a.items() if k[0] == "act " + kind}
        na = sum(acts.values())
        print(f"  {kind:12} {100*t/T:4.0f}% of ticks | hp lost the tick after: {a[('loss next', kind)]/max(t,1):.2f} a tick ({100*a[('loss next', kind)]/max(L,1):.0f}% of all loss), two ticks after: {a[('loss next2', kind)]/max(t,1):.2f} | slammed right after: {1000*a[('slammed', kind)]/max(t,1):.1f} per 1000 ticks ({100*a[('slammed', kind)]/max(SL,1):.0f}% of slams) | when free to act: " + " ".join(f"{k} {100*v/max(na,1):.0f}%" for k, v in sorted(acts.items())))
