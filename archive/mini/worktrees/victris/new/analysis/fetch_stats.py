#!/usr/bin/env python3
import json, sys, time, os, urllib.request, urllib.parse
from concurrent.futures import ThreadPoolExecutor
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "replays", "ladder-data")
def get(u, tries=4):
    for i in range(tries):
        try:
            req = urllib.request.Request(u, headers={"User-Agent": "arena-stats/1.0"})
            return json.load(urllib.request.urlopen(req, timeout=30))
        except Exception as e:
            err = e; time.sleep(1.5 * (i + 1))
    raise err
def strip(o):
    if isinstance(o, dict): return {k: strip(v) for k, v in o.items() if k != "occupancy"}
    if isinstance(o, list): return [strip(x) for x in o]
    return o
def one(mid):
    p = os.path.join(OUT, "stats", mid + ".json")
    if os.path.exists(p): return 0
    try:
        json.dump(strip(get(f"https://victrisarena.com/api/matches/{mid}/stats")), open(p, "w")); return 1
    except Exception as e:
        print(mid, "stats error", e, flush=True); return 0
limit = int(sys.argv[1])
for bot in sys.argv[2:]:
    ms = get(f"https://victrisarena.com/api/matches?bot={urllib.parse.quote(bot)}&limit={limit}")
    ms = ms["matches"] if isinstance(ms, dict) else ms
    json.dump(ms, open(os.path.join(OUT, f"matches-{bot}.json"), "w"))
    with ThreadPoolExecutor(3) as ex: n = sum(ex.map(one, [m["id"] for m in ms]))
    print(bot, len(ms), "matches", n, "new stats", flush=True)
