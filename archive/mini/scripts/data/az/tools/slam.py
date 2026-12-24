import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
out = collections.defaultdict(lambda: collections.Counter())
games = collections.Counter()
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    mp = res = None; obs = {}; outs = {}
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
    games[mp] += 1
    ts = sorted(obs)
    seen_run = 0
    hist = {}
    for t in ts:
        m = obs[t]
        seen_run = seen_run + 1 if m["enemies"] else 0
        hist[t] = seen_run
        s = m["self"]
        p = obs.get(t - 1)
        if p and s["state"] == "stunned" and p["self"]["state"] != "stunned":
            # we were slammed between t-1 and t: how long had we seen them when we chose at t-1
            run = hist.get(t - 1, 0)
            k = "not seen at all" if run == 0 else ("seen 1 tick" if run == 1 else ("seen 2-3" if run <= 3 else ("seen 4-8" if run <= 8 else "seen 9+")))
            out[mp][("us", k)] += 1
            # our state when we chose: could we act?
            ps = p["self"]
            free = ps["state"] == "idle"
            out[mp][("us free", free and ps["cooldowns"].get("move", 0) == 0)] += 1
            out[mp][("us dash ready", ps["cooldowns"].get("dash", 0) == 0 and free)] += 1
            if p["enemies"]:
                e = p["enemies"][0]
                d = max(abs(e["pos"][0] - ps["pos"][0]), abs(e["pos"][1] - ps["pos"][1]))
                out[mp][("us dist", min(d, 6))] += 1
            a = outs.get(t - 1, {})
            act = "dash" if "dash" in a else ("move+attack" if ("move" in a and "attack" in a) else ("attack" if "attack" in a else ("move" if "move" in a else "nothing")))
            out[mp][("us act", act)] += 1
        if p and m["enemies"] and p["enemies"] and m["enemies"][0]["state"] == "stunned" and p["enemies"][0]["state"] != "stunned":
            out[mp][("them", "")] += 1
for mp in sorted(out):
    o = out[mp]; g = games[mp]
    n = sum(v for k, v in o.items() if k[0] == "us")
    print(f"\n{mp}: {g} games; we are slammed {n/g:.2f} a game, we slam them (seen) {o[('them','')]/g:.2f}")
    print("   when we chose the turn before the slam, the opponent had been in sight: " + ", ".join(f"{k[1]} {100*v/n:.0f}%" for k, v in sorted(o.items()) if k[0] == "us"))
    print("   their distance then: " + ", ".join(f"{k[1]}{'+' if k[1]==6 else ''}: {100*v/n:.0f}%" for k, v in sorted(o.items()) if k[0] == "us dist"))
    print(f"   we could step that tick in {100*o[('us free', True)]/n:.0f}%, had dash ready in {100*o[('us dash ready', True)]/n:.0f}%; what we did: " + ", ".join(f"{k[1]} {100*v/n:.0f}%" for k, v in sorted(o.items()) if k[0] == "us act"))
