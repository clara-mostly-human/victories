# python3 movemix.py <bot[,bot]> [day-glob]: what the bot did with the opponent in sight, by release and map:
# how far apart, how often it stepped when it could, reversed its last step, dashed, fired, and hp lost a tick.
import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bots = sys.argv[1].split(","); days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-22"
OPP = {"N": "S", "S": "N", "E": "W", "W": "E", "NE": "SW", "SW": "NE", "NW": "SE", "SE": "NW"}
A = collections.defaultdict(lambda: collections.Counter())
for bot in bots:
  for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try:
        lines = gzip.open(f, "rt").read().split("\n")
    except Exception:
        continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0]); rel = h.get("release")
    obs = {}; out = {}; mp = None
    for line in lines[1:]:
        if not line: continue
        if '"observation"' in line[:80]:
            m = json.loads(line)["msg"]; obs[m["tick"]] = m
        elif line.startswith('{"t":"out"'):
            m = json.loads(line).get("msg", {})
            if isinstance(m, dict) and "tick" in m: out[m["tick"]] = m
        elif '"type":"end"' in line[:120]:
            e = json.loads(line)["msg"]; mp = (e.get("stats") or {}).get("map")
    if not mp: continue
    c = A[(rel, mp)]; c["games"] += 1
    last = None
    for t in sorted(obs):
        o = obs[t]; me = o["self"]
        if not o["enemies"]: last = None; continue
        en = o["enemies"][0]
        d = max(abs(me["pos"][0] - en["pos"][0]), abs(me["pos"][1] - en["pos"][1]))
        c["ticks"] += 1; c["dist"] += d; c["near3"] += d <= 3; c["near2"] += d <= 2
        c["ready2"] += me["cooldowns"]["dash"] == 0 and me["cooldowns"]["repulsor"] == 0
        c["their_dash"] += en.get("dash_cooldown", 1) == 0
        nxt = obs.get(t + 1)
        if nxt:
            c["hp_ticks"] += 1; c["hp_lost"] += max(0, me["hp"] - nxt["self"]["hp"])
            if nxt["enemies"]: c["hp_dealt"] += max(0, en["hp"] - nxt["enemies"][0]["hp"])
        if me["state"] != "idle": continue
        a = out.get(t, {})
        cd = me["cooldowns"]
        if cd["move"] == 0:
            c["can_move"] += 1
            if "move" in a:
                c["moved"] += 1
                if nxt and nxt["enemies"]:
                    e2 = nxt["enemies"][0]; d2 = max(abs(nxt["self"]["pos"][0] - en["pos"][0]), abs(nxt["self"]["pos"][1] - en["pos"][1]))
                    c["toward"] += d2 < d; c["away"] += d2 > d
                if last and OPP.get(last) == a["move"]: c["reversed"] += 1
                last = a["move"]
        if cd["dash"] == 0:
            c["can_dash"] += 1; c["dashed"] += "dash" in a
        if cd["ranged"] == 0:
            c["can_shoot"] += 1; c["shot"] += a.get("attack", {}).get("name") == "ranged"
        if cd["repulsor"] == 0 and d <= 4:
            c["can_push"] += 1; c["pushed"] += a.get("attack", {}).get("name") == "repulsor"
        c["idle_ticks"] += 1; c["nothing"] += not any(k in a for k in ("move", "dash", "attack"))
def pc(a, b): return f"{100 * a / max(b, 1):5.1f}%"
for (rel, mp) in sorted(A):
    c = A[(rel, mp)]
    if c["games"] < 8: continue
    print(f"{rel} {mp:10} games {c['games']:3} in-sight ticks a game {c['ticks']/c['games']:5.1f} | apart {c['dist']/max(c['ticks'],1):4.2f}, within 3: {pc(c['near3'], c['ticks'])} within 2: {pc(c['near2'], c['ticks'])} | stepped {pc(c['moved'], c['can_move'])} (toward {pc(c['toward'], c['moved'])} away {pc(c['away'], c['moved'])} reversed {pc(c['reversed'], c['moved'])}) | dashed {pc(c['dashed'], c['can_dash'])} | shot {pc(c['shot'], c['can_shoot'])} | pushed {pc(c['pushed'], c['can_push'])} | did nothing {pc(c['nothing'], c['idle_ticks'])} | hp lost per 100 in-sight ticks {100*c['hp_lost']/max(c['hp_ticks'],1):5.1f}, dealt {100*c['hp_dealt']/max(c['hp_ticks'],1):5.1f} | dash and push both ready {pc(c['ready2'], c['ticks'])}, their dash ready {pc(c['their_dash'], c['ticks'])}")
