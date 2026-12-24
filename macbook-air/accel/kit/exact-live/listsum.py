"""listsum.py PRICED.jsonl [NET LINES]: how much of what our first choice gives up is the list of turns, not the choosing"""
import json, sys
net, lines = (sys.argv[2], int(sys.argv[3])) if len(sys.argv) > 2 else ("big", 20000)
for sight in (True, False):
    n = 0; top = lst = 0.0; costly = part = 0; unk = 0
    for l in open(sys.argv[1]):
        d = json.loads(l)
        for r in d["rows"]:
            if "nets" not in r or r["sight"] != sight: continue
            q = [x for x in r["nets"] if x["net"] == net and x["lines"] == lines]
            if not q or q[0]["top_loss"] is None: continue
            q = q[0]; n += 1; top += max(0, q["top_loss"])
            if q["top_loss"] >= 0.5:
                costly += 1
                if q["list_loss"] is None: unk += 1
                else: lst += max(0, q["list_loss"]); part += q["list_loss"] >= 0.5
    if n: print(f"{'in sight' if sight else 'out of sight'}: {n} positions, first choice gives up {top/n:.2f} hp a use, the list alone {lst/n:.2f}; costly {costly}, of them with 0.5 hp or more due to the list {part}, not priced {unk}")
