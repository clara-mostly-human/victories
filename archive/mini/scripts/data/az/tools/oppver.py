# python3 oppver.py <bot> <opp1,opp2,...> [day-glob]: our record against each version of the named
# opponents (the end message carries opponent_version), with first and last time seen (UTC). Read only.
import gzip, json, sys, glob, os, time, collections
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; OPP = set(sys.argv[2].split(",")); days = sys.argv[3] if len(sys.argv) > 3 else "2026-11-22"
rec = collections.defaultdict(lambda: [0, 0, 10**18, 0, collections.Counter()])
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0]); head = "\n".join(lines[1:6])
    if not any('"name":"%s"' % o in head for o in OPP): continue
    opp = None; end = None
    for line in lines[1:6] + lines[-4:]:
        if not line: continue
        try: r = json.loads(line)
        except Exception: continue
        m = r.get("msg")
        if isinstance(m, dict) and m.get("type") == "hello": opp = m["opponent"]["name"]
        if isinstance(m, dict) and m.get("type") == "end": end = m
    if opp not in OPP or end is None or end["result"] not in ("win", "loss"): continue
    k = (opp, end.get("opponent_version")); x = rec[k]
    x[0 if end["result"] == "win" else 1] += 1
    ts = h.get("started_ms") or 0; x[2] = min(x[2], ts); x[3] = max(x[3], ts); x[4][h.get("release", "?")[:3]] += 1
for (opp, ver), x in sorted(rec.items(), key=lambda kv: (kv[0][0], kv[1][2])):
    t = lambda ms: time.strftime("%d %H:%M", time.gmtime(ms / 1000))
    print(f"{opp:16} {str(ver):7} {x[0]:3}-{x[1]:<3} first {t(x[2])} last {t(x[3])} our releases {dict(x[4])}")
