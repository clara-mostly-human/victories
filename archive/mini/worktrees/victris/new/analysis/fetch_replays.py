#!/usr/bin/env python3
import json, sys, time, os, glob, urllib.request
from concurrent.futures import ThreadPoolExecutor
B = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "replays")
ids = {}
for f in glob.glob(os.path.join(B, "ladder-data", "matches-*.json")):
    for m in json.load(open(f)): ids[m["id"]] = m["replay_url"]
def one(kv):
    mid, u = kv; p = os.path.join(B, "corpus", mid + ".jsonl.gz")
    if os.path.exists(p): return 0
    for i in range(3):
        try:
            req = urllib.request.Request(u, headers={"User-Agent": "arena-stats/1.0"})
            open(p, "wb").write(urllib.request.urlopen(req, timeout=30).read()); return 1
        except Exception as e: err = e; time.sleep(1 + i)
    print(mid, err, flush=True); return 0
with ThreadPoolExecutor(4) as ex: n = sum(ex.map(one, ids.items()))
print(len(ids), "matches known,", n, "replays downloaded")
