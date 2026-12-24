# python3 byrel.py <bot> [day-glob]: the bot's own games by release and map: record, damage taken
# and dealt by source a game, stuns, lost turns, answers not by the process, answer times.
import gzip, json, sys, glob, collections, os, statistics
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-2[12]"
G = []
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try:
        lines = gzip.open(f, "rt").read().split("\n")
    except Exception:
        continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    end = None; opp = None; myid = None; foot = None
    seen = {}; delays = []; other = 0
    for line in lines[1:]:
        if not line: continue
        if '"observation"' in line[:80]:
            r = json.loads(line); seen[r["msg"]["tick"]] = r["ts"]
        elif line.startswith('{"t":"out"'):
            r = json.loads(line); m = r.get("msg", {})
            if isinstance(m, dict) and "tick" in m:
                if r.get("by") != "process": other += 1
                elif m["tick"] in seen: delays.append(r["ts"] - seen[m["tick"]])
        elif '"hello"' in line[:80]:
            m = json.loads(line)["msg"]; opp = m["opponent"]["name"]; myid = m["bot_id"]
        elif '"type":"end"' in line[:120]:
            end = json.loads(line)["msg"]
        elif '"footer"' in line:
            foot = json.loads(line)
    if not end or not end.get("stats"): continue
    st = end["stats"]
    me = [x for x in st["fighters"] if x["id"] == myid][0]
    th = [x for x in st["fighters"] if x["id"] != myid][0]
    G.append(dict(map=st["map"], res=end["result"], ticks=st["ticks"], opp=opp, me=me, th=th, rel=h.get("release"), start=h.get("started_ms"), lost=(foot or {}).get("lost_turns", 0), other=other,
                  med=statistics.median(delays) if delays else 0, late=sum(d > 700 for d in delays), n=len(delays)))
def rate(gs):
    w = sum(g["res"] == "win" for g in gs); l = sum(g["res"] == "loss" for g in gs); d = len(gs) - w - l
    return f"{w}-{l}-{d} ({100*(w+0.5*d)/max(len(gs),1):.0f}%)"
def avg(gs, fn): return sum(fn(g) for g in gs) / max(len(gs), 1)
print(bot, len(G), "games")
for rel in sorted(set(g["rel"] for g in G)):
    for think in ("fast", "slow"):
        for mp in sorted(set(g["map"] for g in G)):
            gs = [g for g in G if g["rel"] == rel and g["map"] == mp and ((g["med"] >= 220) == (think == "slow"))]
            if len(gs) < 5: continue
            src = lambda side, k: avg(gs, lambda g: g[side]["dealt_by_source"].get(k, 0))
            print(f"{rel} {mp:10} think {avg(gs, lambda g: g['med']):3.0f} ms n={len(gs):3} {rate(gs):16} | taken: shot {src('th','ranged'):3.0f} slam {src('th','wall_slam'):4.1f} push {src('th','repulsor'):4.1f} frost {src('th','frostburst'):4.1f} | dealt: shot {src('me','ranged'):3.0f} slam {src('me','wall_slam'):4.1f} | slams taken {avg(gs, lambda g: g['th']['wall_slams']):.2f} made {avg(gs, lambda g: g['me']['wall_slams']):.2f} | lost turns {avg(gs, lambda g: g['lost']):.2f} not-by-process {avg(gs, lambda g: g['other']):.2f} over 700 ms {avg(gs, lambda g: g['late']):.2f}")
