"""exactsum.py OUT.jsonl: what our search's choices give away against the exact 5-tick answers, in hp"""
import json, sys, collections
import statistics as st
rows = collections.defaultdict(list); n = collections.Counter(); none = collections.Counter(); games = collections.defaultdict(set)
for l in open(sys.argv[1]):
    d = json.loads(l)
    for r in d["rows"]:
        if "nets" not in r: continue
        s = "in sight" if r["sight"] else "out of sight"
        n[s] += 1; games[s].add(d["g"])
        if r["real_loss"] is not None: rows[s, "the turn really played", "top"].append((d["g"], r["real_loss"], r["worth"]))
        for q in r["nets"]:
            k = f'{q["net"]} net, {q["lines"]:,} lines'
            for what in ("top", "mix", "pure"):
                v = q.get(what + "_loss")
                if v is None: none[s, k, what] += 1
                else: rows[s, k, what].append((d["g"], max(0.0, v), r["worth"]))
def mean(v):
    # the spread over games, since positions of one game are alike
    by = collections.defaultdict(list)
    for g, x, _ in v: by[g].append(x)
    m = sum(x for _, x, _ in v) / len(v)
    var = sum((sum(x) - m * len(x)) ** 2 for x in by.values()) / len(v) ** 2
    return m, 1.96 * var ** 0.5
for s in ("in sight", "out of sight"):
    if not n[s]: continue
    print(f"{s}: {n[s]} positions from {len(games[s])} games")
    for (a, k, w), v in rows.items():
        if a != s: continue
        m, e = mean(v); x = [q[1] for q in v]
        name = {"top": "most searched turn, hp given up a use", "mix": "whole mix, against the best answer", "pure": "always that turn, and they expect it"}[w]
        print(f"   {k:24} {name:42} {m:5.2f} +- {e:.2f}; over 1 hp in {100*sum(q > 1 for q in x)/len(x):3.0f}%, over 5 hp in {100*sum(q > 5 for q in x)/len(x):3.0f}% ({len(x)} positions, {none[a, k, w]} not priced)")
