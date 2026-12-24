# python3 clocksim.py <bot> [day-glob] [release-prefix]: what the tracker's think cap would allow a tick
# if the playbook asked for more than 300 ms, replayed over the bot's real games (the server's own
# charge a tick from self.budget_ms_left). A tick charged 200 ms or more counts as a searched tick; its
# charge beyond the 300 ms asked is taken as connection time. Read only.
import gzip, json, sys, glob, collections, os, statistics
root = os.path.expanduser("~/mnt/victris/data/fights")
bot = sys.argv[1]; days = sys.argv[2] if len(sys.argv) > 2 else "2026-11-22"; relp = sys.argv[3] if len(sys.argv) > 3 else ""
NOW = 300; RESERVE = 25000; OVER = 125; MAXT = 600; LIMIT = 600
games = collections.defaultdict(list)
for f in sorted(glob.glob(f"{root}/{days}/*-{bot}.jsonl.gz")):
    try: lines = gzip.open(f, "rt").read().split("\n")
    except Exception: continue
    if not lines or not lines[0]: continue
    h = json.loads(lines[0])
    if not (h.get("release") or "").startswith(relp): continue
    mp = None; seq = []; prev = None
    for line in lines[1:]:
        if '"hello"' in line[:80]: mp = json.loads(line)["msg"]["map_name"]
        elif '"observation"' in line[:80]:
            m = json.loads(line)["msg"]; b = m["self"].get("budget_ms_left")
            if b is None: continue
            if prev is not None: seq.append((prev[0], prev[1] - b, prev[2]))
            prev = (m["tick"], b, bool(m["enemies"]))
    if mp and len(seq) > 30: games[mp].append(seq)
def sim(seq, W, pad=0):
    # pad: carry the game on to tick 600 with every tick searched (the worst case)
    left = 300000; caps = []; searched = 0
    ticks = list(seq) + [(t, NOW + 40, True) for t in range(seq[-1][0] + 1, pad)]
    for tick, charge, seen in ticks:
        if charge >= 200:
            sust = max((max(left - RESERVE, 0)) // max(MAXT - tick, 1) - OVER, 0)
            cap = min(W, 2 * sust, LIMIT)
            if cap < 20: cap = 0
            caps.append((tick, cap)); left -= cap + max(charge - NOW, 0)
        else:
            left -= max(charge, 0)
    return left, caps
for mp in sorted(games):
    gs = games[mp]
    ch = [c for g in gs for (_, c, _) in g]; s_ = [c for c in ch if c >= 200]
    print(f"{mp}: {len(gs)} games; searched ticks {100 * len(s_) / len(ch):.0f}% of ticks, charged {statistics.mean(s_):.0f} ms each; the others {statistics.mean([c for c in ch if c < 200]):.0f} ms")
    for W in (300, 450, 600):
        lefts = []; allcaps = []; by = collections.defaultdict(list); worst = []
        for g in gs:
            left, caps = sim(g, W); lefts.append(left); allcaps += [c for _, c in caps]
            for t, c in caps: by[min(t // 150, 3)].append(c)
            wl, wc = sim(g, W, 600); worst.append((wl, min([c for _, c in wc] or [0])))
        print(f"   ask {W}: think a searched tick {statistics.mean(allcaps):.0f} ms (ticks 0-149 {statistics.mean(by[0] or [0]):.0f}, 150-299 {statistics.mean(by[1] or [0]):.0f}, 300-449 {statistics.mean(by[2] or [0]):.0f}, 450+ {statistics.mean(by[3] or [0]):.0f}); ticks cut below the ask {100 * sum(c < W for c in allcaps) / len(allcaps):.0f}%; lowest {min(allcaps)}; clock left median {statistics.median(lefts) / 1000:.0f} s, least {min(lefts) / 1000:.0f} s | same games carried to tick 600 all in sight: least clock left {min(w[0] for w in worst) / 1000:.0f} s, lowest think {min(w[1] for w in worst)} ms")
