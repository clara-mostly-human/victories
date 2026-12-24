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
    G.append(dict(f=os.path.basename(f), map=st["map"], res=end["result"], ticks=st["ticks"], opp=opp, me=me, th=th))
print(len(G), "games")
tk = lambda g, k: g["me"]["taken_by_source"].get(k, 0)
dl = lambda g, k: g["th"]["taken_by_source"].get(k, 0)
for mp in ("arena-21", "columns-21", "pillars-21"):
    for res in ("win", "loss"):
        sel = [g for g in G if g["map"] == mp and g["res"] == res]; n = len(sel)
        if not n: continue
        avg = lambda fn: sum(fn(g) for g in sel) / n
        print(f"{mp} {res} n={n}: we take ranged {avg(lambda g: tk(g,'ranged')):.0f} frost {avg(lambda g: tk(g,'frostburst')):.0f} repulsor {avg(lambda g: tk(g,'repulsor')):.0f} slam {avg(lambda g: tk(g,'wall_slam')):.0f} | we deal ranged {avg(lambda g: dl(g,'ranged')):.0f} frost {avg(lambda g: dl(g,'frostburst')):.0f} repulsor {avg(lambda g: dl(g,'repulsor')):.0f} slam {avg(lambda g: dl(g,'wall_slam')):.0f} | pushed {avg(lambda g: g['me']['knocked_back']):.1f} v {avg(lambda g: g['th']['knocked_back']):.1f} | stunned {avg(lambda g: g['me']['stunned']):.2f} v {avg(lambda g: g['th']['stunned']):.2f} | power {avg(lambda g: g['me']['pickups'].get('power',0)):.2f} v {avg(lambda g: g['th']['pickups'].get('power',0)):.2f} | healed {avg(lambda g: g['me']['healed']):.0f} v {avg(lambda g: g['th']['healed']):.0f}")
if len(sys.argv) > 3:
    mp = sys.argv[3]
    print(mp, "losses:")
    for g in G:
        if g["map"] == mp and g["res"] == "loss":
            m = g["me"]; t = g["th"]
            print(f"  {g['opp']:24} {g['ticks']:3} ticks | took ranged {tk(g,'ranged'):3} frost {tk(g,'frostburst'):2} repulsor {tk(g,'repulsor'):2} slam {tk(g,'wall_slam'):2} | dealt ranged {dl(g,'ranged'):3} frost {dl(g,'frostburst'):2} repulsor {dl(g,'repulsor'):2} slam {dl(g,'wall_slam'):2} | pushed {m['knocked_back']} v {t['knocked_back']} | stunned {m['stunned']} v {t['stunned']} | power {m['pickups'].get('power',0)} v {t['pickups'].get('power',0)} | healed {m['healed']} v {t['healed']} | their hp left {t['hp']}")
