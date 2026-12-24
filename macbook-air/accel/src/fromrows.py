"""fromrows.py IN.jsonl.gz OUT.jsonl: grow3's rows with a `ties` row, as netbench exact reads them (our_ties, their_ties, our_list, their_list)"""
import collections, gzip, json, sys
c = collections.Counter(); n = 0
def turn(q, t):
    if not isinstance(q, list): return q
    o = {"tick": t}
    if q[0] is not None: o["move"] = q[0]
    if q[1] is not None: o["dash"] = q[1]
    if q[2] is not None: o["attack"] = {"name": q[2]} | ({"target": q[3]} if q[3] is not None else {})
    return o
with open(sys.argv[2], "w") as out:
    for l in gzip.open(sys.argv[1], "rt"):
        d = json.loads(l); r = [x for x in d["rows"] if x.get("d") == 5 and "worth" in x and x.get("ours")]; q = [x for x in d["rows"] if "ties" in x]
        if not r: c["no 5"] += 1; continue
        r = {k: r[-1][k] for k in ("d", "worth", "ours", "theirs")}
        for k, s, j in (("our_ties", "ours", 0), ("their_ties", "theirs", 1)):
            if not q: c["not worked out"] += 1; continue
            v = q[-1][s]
            if v is None: c["not worked out"] += 1; continue
            if v == "all" or (isinstance(v, list) and len(v) == len(d["turns"][j]) and len(v)): r[k] = "all"; c["all"] += 1
            else: r[k] = [turn(d["turns"][j][i] if isinstance(i, int) else i, d["t"]) for i in v]; c["some" if v else "a mix"] += 1
        n += 1; out.write(json.dumps({"g": d["g"], "t": d["t"], "x": d["x"], "hp": d["hp"], "sight": d["sight"], "state": d["state"], "rows": [r]}) + "\n")
print(n, dict(c))
