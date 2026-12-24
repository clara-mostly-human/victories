import gzip, json, sys
f = sys.argv[1]
lo = int(sys.argv[2]) if len(sys.argv) > 2 else 0
hi = int(sys.argv[3]) if len(sys.argv) > 3 else 10**9
obs = {}; acts = {}; other = []
for line in gzip.open(f, "rt"):
    r = json.loads(line)
    m = r.get("msg")
    if r.get("t") == "header": print({k: r[k] for k in ("label", "release", "match")}); continue
    if not isinstance(m, dict):
        other.append(r); continue
    ty = m.get("type")
    if ty == "observation": obs[m["tick"]] = (r["ts"], m)
    elif r.get("t") == "out": acts[m.get("tick", -1)] = (r["ts"], m)
    elif ty not in ("hello",): other.append(r)
prev = None
for t in sorted(obs):
    ts, o = obs[t]
    s = o["self"]; e = o["enemies"]
    a = acts.get(t)
    am = dict(a[1]) if a else None
    lat = (a[0] - ts) if a else None
    if am:
        am.pop("type", None); am.pop("tick", None)
    d = "" if prev is None else (f" d{ s['hp'] - prev:+d}" if s["hp"] != prev else "")
    prev = s["hp"]
    if not (lo <= t <= hi): continue
    es = " ".join(f"E@{x['pos']} hp{x['hp']} {x['state']}{x.get('state_ticks_left','')} cd{ {k:v for k,v in x.get('cooldowns',{}).items() if v} }" for x in e) or "E hidden"
    cd = {k: v for k, v in s["cooldowns"].items() if v and k != "shout"}
    print(f"t{t:3} me@{s['pos']} hp{s['hp']}{d} {s['state']}{s['state_ticks_left'] or ''} slow{s['slow_ticks_left']} cd{cd} buffs{s['buffs']} | {es} | proj{len(o['projectiles'])} areas{len(o['areas'])} | act {json.dumps(am, separators=(',',':')) if am else None} {lat}ms")
for r in other[-4:]: print(json.dumps(r)[:600])
