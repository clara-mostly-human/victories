# python3 tail.py <bot> [day-glob] [release-prefix]: the slow end of the server's charge a tick, and lost turns.
import gzip, json, sys, glob, collections, os
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-22"; relp = sys.argv[3] if len(sys.argv) > 3 else ""
ch = []; lost = 0; games = 0; refused = collections.Counter()
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(relp): continue
    prev = None; games += 1
    for line in lines[1:]:
        if '"observation"' in line[:80]:
            i = line.find('"budget_ms_left":')
            if i < 0: continue
            b = int(line[i + 17:line.find("}", i)].split(",")[0])
            if prev is not None: ch.append(prev - b)
            prev = b
        elif '"t":"footer"' in line: lost += json.loads(line).get("lost_turns", 0)
        elif '"type":"end"' in line[:120]:
            m = json.loads(line)["msg"]
            for x in (m.get("stats") or {}).get("fighters", []):
                if x["name"] == bot:
                    for k, v in x.get("server_idles", {}).items(): refused[k] += v
s = sorted(c for c in ch if c >= 200); n = len(s)
print(f"{games} games, {len(ch)} ticks, {n} searched; lost turns (gateway footer) {lost}; server idles {dict(refused)}")
print("charge of a searched tick: " + ", ".join(f"p{p} {s[min(int(n * p / 100), n - 1)]}" for p in (50, 90, 99, 99.9)) + f", max {s[-1]}")
for lim in (500, 550, 600, 700, 850):
    print(f"   searched ticks charged {lim} ms or more: {sum(c >= lim for c in s)} ({100 * sum(c >= lim for c in s) / n:.3f}%)")
