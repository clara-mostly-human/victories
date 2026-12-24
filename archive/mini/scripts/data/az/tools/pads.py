import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; label = sys.argv[2]
G = []
for f in sorted(glob.glob(f"{root}/2026-11-2[12]/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if h.get("label") != label: continue
    mp = None; res = None; opp = None
    mine = []; theirs = []          # pickup ticks of power pads
    pm = 0; pt = 0; hidden_open = 0; open_ticks = 0
    hp_lost_powered = 0; hp_lost_plain = 0; ticks_them_powered = 0; ticks_me_powered = 0; close_them_powered = 0; seen_them_powered = 0
    prev_hp = None; them_until = -1; ticks = 0; stats = None
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": mp = m["map_name"]; opp = m["opponent"]["name"]
        elif ty == "end": res = m["result"]; stats = m.get("stats")
        elif ty == "observation":
            t = m["tick"]; ticks = t; s = m["self"]
            b = s["buffs"].get("power", 0)
            if b > pm + 0: mine.append(t - (50 - b)) if b > pm else None
            pm = max(b - 1, 0) if b else 0
            e = m["enemies"]
            if t <= 25:
                open_ticks += 1; hidden_open += (not e)
            if e:
                eb = e[0]["buffs"].get("power", 0)
                if eb and t + eb > them_until + 1:
                    theirs.append(t - (50 - eb))
                if eb: them_until = max(them_until, t + eb)
            powered = t <= them_until
            if powered:
                ticks_them_powered += 1
                if e:
                    seen_them_powered += 1
                    d = max(abs(e[0]["pos"][0] - s["pos"][0]), abs(e[0]["pos"][1] - s["pos"][1]))
                    close_them_powered += d <= 4
            if b: ticks_me_powered += 1
            if prev_hp is not None and s["hp"] < prev_hp:
                if powered: hp_lost_powered += prev_hp - s["hp"]
                else: hp_lost_plain += prev_hp - s["hp"]
            prev_hp = s["hp"]
    if res is None: continue
    G.append(dict(map=mp, res=res, opp=opp, mine=mine, theirs=theirs, ticks=ticks, hidden_open=hidden_open / max(open_ticks, 1), lp=hp_lost_powered, ln=hp_lost_plain, tp=ticks_them_powered, mp_=ticks_me_powered, cp=close_them_powered, sp=seen_them_powered))
def rate(gs):
    w = sum(g["res"] == "win" for g in gs); l = sum(g["res"] == "loss" for g in gs); d = len(gs) - w - l
    return f"{w}-{l}-{d} ({100*(w+0.5*d)/max(len(gs),1):.0f}%)" if gs else "none"
print(len(G), "games")
for mp in sorted(set(g["map"] for g in G)):
    gs = [g for g in G if g["map"] == mp]
    print(f"\n{mp}: {rate(gs)}; enemy hidden on {100*sum(g['hidden_open'] for g in gs)/len(gs):.0f}% of ticks 0-25")
    def first(g, who): return sum(1 for x in g[who] if x < 60)
    tab = collections.defaultdict(list)
    for g in gs: tab[(min(first(g, "mine"), 2), min(first(g, "theirs"), 2))].append(g)
    print("  first wave (power pads taken before tick 60): ours/theirs seen")
    for k in sorted(tab): print(f"    we {k[0]} they {k[1]}: {rate(tab[k])}")
    for a in (0, 1, 2):
        sel = [g for g in gs if min(first(g, "mine"), 2) == a]
        print(f"    we took {a} of the first two: {len(sel)} games ({100*len(sel)/len(gs):.0f}%), {rate(sel)}")
    tm = [g["mine"][0] for g in gs if g["mine"]]; tt = [g["theirs"][0] for g in gs if g["theirs"]]
    tm.sort(); tt.sort()
    q = lambda v, p: v[int(p * (len(v) - 1))] if v else None
    print(f"  our first power pad: tick p25 {q(tm,.25)} p50 {q(tm,.5)} p75 {q(tm,.75)} (never in {sum(1 for g in gs if not g['mine'])} games); theirs (when seen): p25 {q(tt,.25)} p50 {q(tt,.5)} p75 {q(tt,.75)}")
    T = sum(g["ticks"] for g in gs); TP = sum(g["tp"] for g in gs)
    LP = sum(g["lp"] for g in gs); LN = sum(g["ln"] for g in gs)
    print(f"  they are powered on {100*TP/T:.0f}% of ticks (we on {100*sum(g['mp_'] for g in gs)/T:.0f}%); hp we lose a tick: {LP/max(TP,1):.2f} while they are powered, {LN/max(T-TP,1):.2f} otherwise; share of our hp loss taken while they are powered {100*LP/max(LP+LN,1):.0f}%")
    print(f"  while they are powered: in sight {100*sum(g['sp'] for g in gs)/max(TP,1):.0f}% of those ticks, within 4 tiles {100*sum(g['cp'] for g in gs)/max(TP,1):.0f}%")
    for name, sel in (("wins", [g for g in gs if g["res"] == "win"]), ("losses", [g for g in gs if g["res"] == "loss"])):
        T = sum(g["ticks"] for g in sel); TP = sum(g["tp"] for g in sel); LP = sum(g["lp"] for g in sel); LN = sum(g["ln"] for g in sel)
        print(f"    {name}: they powered {100*TP/max(T,1):.0f}% of ticks, we {100*sum(g['mp_'] for g in sel)/max(T,1):.0f}%; our hp loss a tick {LP/max(TP,1):.2f} powered / {LN/max(T-TP,1):.2f} not; {100*LP/max(LP+LN,1):.0f}% of our loss while they are powered; within 4 tiles {100*sum(g['cp'] for g in sel)/max(TP,1):.0f}% of their powered ticks")
