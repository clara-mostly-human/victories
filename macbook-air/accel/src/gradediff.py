"""gradediff.py GRADED.jsonl PRICED.jsonl (5-tick, with the start network as "big"): hp the taught network's first choice saves a use, position by position, against the start and the control"""
import json, sys, collections
was = {}
for l in open(sys.argv[2]):
    d = json.loads(l)
    for r in d["rows"]:
        if "nets" in r and max(q["d"] for q in d["rows"] if "ours" in q) == 5:
            for n in r["nets"]:
                if n["net"] == "big" and n["lines"] == 20000: was[d["g"], d["t"]] = n["top_loss"]
new = sys.argv[3] if len(sys.argv) > 3 else "taught"
for ref in ("start", "control"):
    for sight in (None, True, False):
        by = collections.defaultdict(list)
        for l in open(sys.argv[1]):
            d = json.loads(l)
            for r in d["rows"]:
                if "nets" in r and (sight is None or r["sight"] == sight):
                    q = {n["net"]: n["top_loss"] for n in r["nets"]}; q["start"] = was.get((d["g"], d["t"]))
                    if q.get(ref) is not None and q.get(new) is not None: by[d["g"]].append(q[ref] - q[new])
        x = [v for g in by.values() for v in g]
        if not x: continue
        m = sum(x) / len(x); e = 1.96 * sum((sum(g) - m * len(g)) ** 2 for g in by.values()) ** 0.5 / len(x)
        print(f"{new} saves against the {ref}, {'all' if sight is None else 'in sight' if sight else 'out of sight'}: {m:+.2f} +- {e:.2f} hp a use ({len(x)} positions, better in {sum(v > 0.25 for v in x)}, worse in {sum(v < -0.25 for v in x)})")
