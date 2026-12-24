"""fromsolver.py ANSWERS.jsonl.gz OUT.jsonl [IDLE [HP]]: the solver thread's answers (full state, index lists) as the rows netbench exact reads.
IDLE 0: leaves out a side whose whole answer is "do nothing" (it stands first on the list, so it is what a tie gives)
HP 1 or 2: files with the `within` and `gives` lists; the "ties" are then every turn that isn't a sure blunder: it makes sure of
the worth less HP by itself, or gives up at most HP against the other side's best mix. Sides without the lists are left out."""
import collections, gzip, json, sys
keep_idle = len(sys.argv) < 4 or sys.argv[3] != "0"
hp = sys.argv[4] if len(sys.argv) > 4 else None; n = idle = both = 0; tied = collections.Counter()
def turn(q, t):
    o = {"tick": t}
    if q[0] is not None: o["move"] = q[0]
    if q[1] is not None: o["dash"] = q[1]
    if q[2] is not None: o["attack"] = {"name": q[2]} | ({"target": q[3]} if q[3] is not None else {})
    return o
with open(sys.argv[2], "w") as out:
    for l in gzip.open(sys.argv[1], "rt"):
        d = json.loads(l)
        if "5" not in d["answers"]: continue
        a = d["answers"]["5"]; me = d["us"]; t = d["tick"]; f = d["state"]["fighters"]
        mix = {k: [[d[f"turns_{s}"][i] if isinstance(i, int) else i, p] for i, p in a[s]] for k, s in (("ours", "us"), ("theirs", "them"))}
        n += 1; dead = [len(m) == 1 and all(v is None for v in m[0][0]) for m in mix.values()]; idle += sum(dead); both += all(dead)
        # ties: every turn that makes sure of the worth by itself ("all": every turn does; []: only the mix does)
        ties = {}
        for k, s in (("our_ties", "us"), ("their_ties", "them")):
            q = a.get(f"ties_{s}")
            if hp:
                sets = [(a.get(f"{w}_{s}") or {}).get(hp) for w in ("within", "gives")]
                q = None if None in sets else "all" if "all" in sets else sorted(set(sets[0]) | set(sets[1]))
                if q is None or len(q) == len(d[f"turns_{s}"]): q = "all" # (not worked out: nothing is taught, as where all are fine)
            if q and q != "all": ties[k.replace("ties", "list")] = [turn(d[f"turns_{s}"][i], t) for i in range(len(d[f"turns_{s}"]))]
            if q is not None: ties[k] = q if q == "all" else [turn(d[f"turns_{s}"][i] if isinstance(i, int) else i, t) for i in q]
            tied[k + (": not worked out" if q is None else ": all" if q == "all" else ": none, a mix" if not q else ": some")] += 1
        row = {"d": 5, "worth": a["worth"]} | {k: ([] if dead[j] and not keep_idle else [[turn(q, t), p] for q, p in m]) for j, (k, m) in enumerate(mix.items())} | ties
        out.write(json.dumps({"g": d["game"], "t": t, "x": me, "hp": [f[me]["hp"], f[1 - me]["hp"]], "sight": d["sight"], "state": d["state"], "rows": [row]}) + "\n")
print(f"{n} positions 5 ticks deep, {idle} of {2 * n} sides' whole answer is to do nothing, in {both} positions both sides'")
if any("not worked" not in k for k in tied): print(dict(tied))
