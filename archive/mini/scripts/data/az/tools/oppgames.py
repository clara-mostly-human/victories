# python3 oppgames.py <bot> <opp1,opp2,...> [day-glob] [release-prefix] [map-prefix]: one line a game
# against the named opponents, then averages for wins and for losses. Read only.
# hp lead = our hp minus theirs (theirs as last seen) at ticks 100/200/300/400; first = who took the
# first power pad; lost: plain / stunned / while they are powered (as how.py).
import gzip, json, sys, glob, collections, os, time
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(","))
days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
relp = sys.argv[4] if len(sys.argv) > 4 else ""; mapp = sys.argv[5] if len(sys.argv) > 5 else ""
rows = []
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(relp): continue
    head = "\n".join(lines[1:8])
    if "ALL" not in OPP and not any('"name":"%s"' % o in head for o in OPP): continue
    opp = mp = res = st = myid = None; obs = {}
    for line in lines[1:]:
        if not line: continue
        r = json.loads(line); m = r.get("msg")
        if not isinstance(m, dict): continue
        ty = m.get("type")
        if ty == "hello": opp = m["opponent"]["name"]; mp = m["map_name"]; myid = m["bot_id"]
        elif ty == "end": res = m["result"]; st = m.get("stats")
        elif ty == "observation": obs[m["tick"]] = m
    if res is None or st is None or ("ALL" not in OPP and opp not in OPP) or not mp.startswith(mapp): continue
    them_until = my_until = -1; lost = collections.Counter(); dealt = collections.Counter(); prev = None; eprev = None
    ehp = None; lead = {}; first = None; hidden = 0; mypow = 0; thpow = 0
    for t in sorted(obs):
        m = obs[t]; s = m["self"]; e = m["enemies"]
        if not e: hidden += 1
        if e and e[0]["buffs"].get("power"):
            if t > them_until + 1:
                thpow += 1
                if first is None: first = "they"
            them_until = t + e[0]["buffs"]["power"]
        if s["buffs"].get("power"):
            if t > my_until + 1:
                mypow += 1
                if first is None: first = "we"
            my_until = t + s["buffs"]["power"]
        if prev is not None and s["hp"] < prev["hp"]:
            d = prev["hp"] - s["hp"]; k = []
            if prev["state"] == "stunned" or s["state"] == "stunned": k.append("stun")
            if t - 1 <= them_until: k.append("pow")
            lost["+".join(k) or "plain"] += d
        if e and eprev is not None and e[0]["hp"] < eprev[0]:
            d = eprev[0] - e[0]["hp"]; k = []
            if eprev[1] == "stunned" or e[0]["state"] == "stunned": k.append("stun")
            if t - 1 <= my_until: k.append("pow")
            dealt["+".join(k) or "plain"] += d
        prev = s
        if e: eprev = (e[0]["hp"], e[0]["state"]); ehp = e[0]["hp"]
        for c in (100, 200, 300, 400):
            if t == c and ehp is not None: lead[c] = s["hp"] - ehp
    me = [x for x in st["fighters"] if x["id"] == myid][0]; th = [x for x in st["fighters"] if x["id"] != myid][0]
    rows.append(dict(res=res, opp=opp, map=mp, ticks=st["ticks"], lost=lost, dealt=dealt, me=me, th=th, lead=lead, first=first,
                     hidden=hidden, start=h.get("started_ms") or 0, rel=h.get("release") or "?", match=h.get("match")))
def L(c): return f"{c['plain']:3}/{c['stun'] + c['stun+pow']:3}/{c['pow'] + c['stun+pow']:3}"
QUIET = "ALL" in OPP
if not QUIET: print("time   map      opponent          res  ticks first | hp lead @100 @200 @300 @400 | we lose plain/stun/pow | they lose | power we-they heal we-they slams we-they | hidden | match")
for r in ([] if QUIET else sorted(rows, key=lambda r: (r["map"], r["start"]))):
    ld = " ".join(f"{r['lead'].get(c, ''):>4}" for c in (100, 200, 300, 400))
    pk = lambda x, k: x["pickups"].get(k, 0)
    print(f"{time.strftime('%H:%M', time.gmtime(r['start'] / 1000))}  {r['map'][:7]:8} {r['opp'][:16]:16}  {r['res'][:4]:4} {r['ticks']:4}  {str(r['first']):5}| {ld} | {L(r['lost'])} | {L(r['dealt'])} | {pk(r['me'], 'power')}-{pk(r['th'], 'power')}  {pk(r['me'], 'health')}-{pk(r['th'], 'health')}  {r['me']['wall_slams']}-{r['th']['wall_slams']} | {r['hidden']:3} | {r['match']}")
def show(name, sel):
    if not sel: return
    n = len(sel); a = lambda f: sum(f(r) for r in sel) / n
    print(f"{name}: {n} games, {a(lambda r: r['ticks']):.0f} ticks; first power pad ours in {sum(r['first'] == 'we' for r in sel)}, theirs in {sum(r['first'] == 'they' for r in sel)}")
    print(f"   hp lead at 100/200/300/400: " + " / ".join(f"{sum(r['lead'][c] for r in sel if c in r['lead']) / max(sum(c in r['lead'] for r in sel), 1):+.0f}" for c in (100, 200, 300, 400)))
    for who, key in (("we lose", "lost"), ("they lose (seen)", "dealt")):
        print(f"   {who}: plain {a(lambda r: r[key]['plain']):.0f}, stunned {a(lambda r: r[key]['stun'] + r[key]['stun+pow']):.0f}, while the other is powered {a(lambda r: r[key]['pow'] + r[key]['stun+pow']):.0f}, total {a(lambda r: sum(r[key].values())):.0f}")
    print(f"   power pads we {a(lambda r: r['me']['pickups'].get('power', 0)):.2f} they {a(lambda r: r['th']['pickups'].get('power', 0)):.2f}; health pads we {a(lambda r: r['me']['pickups'].get('health', 0)):.2f} they {a(lambda r: r['th']['pickups'].get('health', 0)):.2f}; slams we {a(lambda r: r['me']['wall_slams']):.2f} they {a(lambda r: r['th']['wall_slams']):.2f}; hidden ticks {a(lambda r: r['hidden']):.0f}")
    print(f"   whole game: damage we deal {a(lambda r: r['me']['damage_dealt']):.0f}, take {a(lambda r: r['me']['damage_taken']):.0f} (zone {a(lambda r: r['me']['taken_by_source'].get('zone', 0)):.0f}, slams {a(lambda r: r['me']['taken_by_source'].get('wall_slam', 0)):.0f}); they take from the zone {a(lambda r: r['th']['taken_by_source'].get('zone', 0)):.0f}, slams {a(lambda r: r['th']['taken_by_source'].get('wall_slam', 0)):.0f}; healed we {a(lambda r: r['me']['healed']):.0f} they {a(lambda r: r['th']['healed']):.0f}; hp left we {a(lambda r: r['me']['hp']):.0f} they {a(lambda r: r['th']['hp']):.0f}; think ms we {a(lambda r: r['me']['timing']['mean_ms']):.0f} they {a(lambda r: r['th']['timing']['mean_ms']):.0f}")
    for w in ("ranged", "frostburst", "repulsor"):
        u = lambda side: sum(r[side]["weapons"].get(w, {}).get("uses", 0) for r in sel); hh = lambda side: sum(r[side]["weapons"].get(w, {}).get("hits", 0) for r in sel)
        print(f"   {w}: we {u('me') / n:.1f} uses {100 * hh('me') / max(u('me'), 1):.0f}% hit; they {u('th') / n:.1f} uses {100 * hh('th') / max(u('th'), 1):.0f}% hit; damage we {sum(r['me']['weapons'].get(w, {}).get('damage', 0) for r in sel) / n:.0f} they {sum(r['th']['weapons'].get(w, {}).get('damage', 0) for r in sel) / n:.0f}")
for mp in sorted(set(r["map"] for r in rows)):
    show(f"{mp} wins", [r for r in rows if r["map"] == mp and r["res"] == "win"])
    show(f"{mp} losses", [r for r in rows if r["map"] == mp and r["res"] == "loss"])
show("ALL wins", [r for r in rows if r["res"] == "win"])
show("ALL losses", [r for r in rows if r["res"] == "loss"])
