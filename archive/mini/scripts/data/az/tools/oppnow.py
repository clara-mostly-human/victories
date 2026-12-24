# python3 oppnow.py <bot> [day-glob] [release-prefix] [min think ms]: the bot's own games of one release
# (slow-think games only when a minimum is given): when they were played, record by map, and the
# record against each opponent that beat us, by map. Read only.
import gzip, json, sys, glob, collections, os, statistics, time
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-22"
relp = sys.argv[3] if len(sys.argv) > 3 else ""; minthink = float(sys.argv[4]) if len(sys.argv) > 4 else 0
G = []
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try:
        lines = gzip.open(f, "rt").read().split("\n")
    except Exception:
        continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    end = None; opp = None; myid = None; seen = {}; delays = []
    for line in lines[1:]:
        if not line: continue
        if '"observation"' in line[:80]:
            r = json.loads(line); seen[r["msg"]["tick"]] = r["ts"]
        elif line.startswith('{"t":"out"'):
            r = json.loads(line); m = r.get("msg", {})
            if isinstance(m, dict) and "tick" in m and r.get("by") == "process" and m["tick"] in seen:
                delays.append(r["ts"] - seen[m["tick"]])
        elif '"hello"' in line[:80]:
            m = json.loads(line)["msg"]; opp = m["opponent"]["name"]; myid = m["bot_id"]
        elif '"type":"end"' in line[:120]:
            end = json.loads(line)["msg"]
    if not end or not end.get("stats"): continue
    G.append(dict(map=end["stats"]["map"], res=end["result"], opp=opp, rel=h.get("release") or "?", start=h.get("started_ms") or 0, med=statistics.median(delays) if delays else 0))
def rate(gs):
    w = sum(g["res"] == "win" for g in gs); l = sum(g["res"] == "loss" for g in gs); d = len(gs) - w - l
    return f"{w}-{l}-{d}"
hm = lambda ms: time.strftime("%H:%MZ", time.gmtime(ms / 1000))
print("releases seen:")
for rel in sorted(set(g["rel"] for g in G), key=lambda r: min(g["start"] for g in G if g["rel"] == r)):
    gs = [g for g in G if g["rel"] == rel]
    print(f"  {rel}: {len(gs)} games, {hm(min(g['start'] for g in gs))} to {hm(max(g['start'] for g in gs))}, median think {statistics.median(g['med'] for g in gs):.0f} ms, {rate(gs)}")
S = [g for g in G if g["rel"].startswith(relp) and g["med"] >= minthink]
print(f"\n{bot}, release {relp or 'any'}, think >= {minthink:.0f} ms: {len(S)} games, {rate(S)}")
for mp in sorted(set(g["map"] for g in S)):
    print(f"  {mp}: {rate([g for g in S if g['map'] == mp])}")
by = collections.defaultdict(list)
for g in S: by[g["opp"]].append(g)
print("\nopponents that beat us (most losses first): all | arena | columns | pillars")
for opp, gs in sorted(by.items(), key=lambda kv: -sum(g["res"] == "loss" for g in kv[1])):
    if not any(g["res"] == "loss" for g in gs): continue
    print(f"  {opp:24} {rate(gs):9} | " + " | ".join(rate([g for g in gs if g["map"].startswith(m)]) for m in ("arena", "columns", "pillars")))
won = [o for o, gs in by.items() if not any(g["res"] == "loss" for g in gs)]
print(f"\nno loss against {len(won)} opponents ({sum(len(by[o]) for o in won)} games)")
