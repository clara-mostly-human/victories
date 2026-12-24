# python3 thinkrec.py <bot> [day-glob] [release-prefix]: the bot's record by how long it thought a searched
# tick (median server charge of ticks charged 200 ms or more), with times, and against the same opponents.
import gzip, json, sys, glob, collections, os, statistics, time
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-22"; relp = sys.argv[3] if len(sys.argv) > 3 else ""
G = []
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(relp): continue
    opp = None; end = None; prev = None; ch = []
    for line in lines[1:]:
        if '"hello"' in line[:80]: opp = json.loads(line)["msg"]["opponent"]["name"]
        elif '"observation"' in line[:80]:
            i = line.find('"budget_ms_left":')
            if i < 0: continue
            b = int(line[i + 17:line.find("}", i)].split(",")[0])
            if prev is not None: ch.append(prev - b)
            prev = b
        elif '"type":"end"' in line[:120]: end = json.loads(line)["msg"]
    if not end or not end.get("stats"): continue
    s = [c for c in ch if c >= 120]
    G.append(dict(opp=opp, res=end["result"], map=end["stats"]["map"], rel=h.get("release"), start=h.get("started_ms") or 0, think=statistics.median(s) if s else 0))
hm = lambda ms: time.strftime("%H:%MZ", time.gmtime(ms / 1000))
def rate(gs):
    w = sum(g["res"] == "win" for g in gs); l = sum(g["res"] == "loss" for g in gs)
    return f"{w}-{l}-{len(gs) - w - l} ({100 * w / max(len(gs), 1):.0f}%)"
def band(g): return "under 280" if g["think"] < 280 else "280 up"
for rel in sorted(set(g["rel"] for g in G), key=lambda r: min(g["start"] for g in G if g["rel"] == r)):
    for b in ("under 280", "280 up"):
        gs = [g for g in G if g["rel"] == rel and band(g) == b]
        if not gs: continue
        print(f"{rel} charge a searched tick {b}: {len(gs)} games {hm(min(g['start'] for g in gs))}-{hm(max(g['start'] for g in gs))}, median {statistics.median(g['think'] for g in gs):.0f} ms: {rate(gs)}; " + ", ".join(f"{m[:-3]} {rate([g for g in gs if g['map'] == m])}" for m in sorted(set(g['map'] for g in gs))))
HEAVY = {"stefbot0x03", "stefbot0x03-a", "stefbot0x03-b", "Smasher-Rook"}
for rel in sorted(set(g["rel"] for g in G), key=lambda r: min(g["start"] for g in G if g["rel"] == r)):
    for b in ("under 280", "280 up"):
        gs = [g for g in G if g["rel"] == rel and band(g) == b]
        if not gs: continue
        print(f"{rel} {b}: against the four heavy thinkers {rate([g for g in gs if g['opp'] in HEAVY])}, Shelbot5 {rate([g for g in gs if g['opp'] == 'Shelbot5'])}, the rest {rate([g for g in gs if g['opp'] not in HEAVY and g['opp'] != 'Shelbot5'])}")
