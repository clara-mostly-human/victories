import json, re
J = "/Users/me/.claude/projects/-Users-mike-Projects-victris/22f62700-fbcd-4f3d-86d2-4b455a47b44c.jsonl"
seen = set()
def walk(o):
    if isinstance(o, str): yield o
    elif isinstance(o, dict):
        for v in o.values(): yield from walk(v)
    elif isinstance(o, list):
        for v in o: yield from walk(v)
for l in open(J, errors="replace"):
    try: d = json.loads(l)
    except Exception: continue
    for s in walk(d.get("message", {})):
        for m in re.finditer(r"[^.\n]{0,200}(?:teacher|taught by|made by|lesson makers?|machines)[^.\n]{0,250}", s):
            t = m.group(0).strip()
            if re.search(r"columns", t) and re.search(r"steps-plain|repaired|x2|night-exact|new-plain", t) and t[:120] not in seen:
                seen.add(t[:120]); print(d.get("timestamp", "")[11:16], "|", t[:420])
