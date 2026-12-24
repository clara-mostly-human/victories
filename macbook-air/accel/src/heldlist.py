"""heldlist.py PRICED.jsonl OUT: every priced position of the games `netbench exact` holds out, costly for the old network or not
(grading only on its mistakes would make any other network look better)"""
import json, sys
def held(g):
    h = 0xcbf29ce484222325
    for b in g.encode(): h = ((h ^ b) * 0x100000001b3) & (2**64 - 1)
    return (h >> 20 & 0xffff) % 5 == 0
s = []; n = 0
for l in open(sys.argv[1]):
    d = json.loads(l)
    if any("nets" in r for r in d["rows"]):
        n += 1
        if held(d["g"]): s.append(f'{d["g"]} {d["t"]}\n')
s = list(dict.fromkeys(s)); open(sys.argv[2], "w").writelines(s); print(f"{n} priced, {len(s)} of them from games held out")
