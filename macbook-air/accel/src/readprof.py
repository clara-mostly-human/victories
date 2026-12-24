import re, sys, subprocess, collections
f, dwarf, kind = sys.argv[1], sys.argv[2], sys.argv[3]
load = None; nodes = []; on = False
for l in open(f, errors="replace"):
    if l.startswith("Load Address"): load = l.split()[-1]
    if l.startswith("Call graph"): on = True; continue
    if on and l.startswith("Total number"): break
    if not on: continue
    m = re.match(r"^([ +!:|]*)(\d+) (.*)$", l)
    if not m: continue
    a = re.search(r"\[(0x[0-9a-f]+)", l)
    nodes.append((len(m.group(1)), int(m.group(2)), m.group(3), a.group(1) if a else None))
self_ = collections.Counter(); stack = []; own = [n[1] for n in nodes]; par = [None] * len(nodes)
for i, n in enumerate(nodes):
    while stack and nodes[stack[-1]][0] >= n[0]: stack.pop()
    if stack: own[stack[-1]] -= n[1]; par[i] = stack[-1]
    stack.append(i)
addrs = sorted({n[3] for n in nodes if n[3] and "(in %s)" % kind in n[2]})
out = subprocess.run(["atos", "-i", "-o", dwarf, "-l", load] + addrs, capture_output=True, text=True).stdout.split("\n\n")
sym = {a: o.strip().split("\n") for a, o in zip(addrs, out)}
def chain(i):
    c = []
    while i is not None:
        n = nodes[i]
        c += sym.get(n[3], [n[2]]) if n[3] in sym else [n[2]]
        i = par[i]
    return c
total = 0; cat = collections.Counter(); inner = collections.Counter()
rules = [r.split("=", 1) for r in sys.argv[4:]]
for i, n in enumerate(nodes):
    if own[i] <= 0: continue
    c = chain(i); s = "\n".join(c)
    if re.search(r"semaphore|__psynch|_wait\b|ulock|start  \(in dyld|sample", c[0]) or "thread_start" not in s: continue
    total += own[i]
    for name, r in rules:
        hit = next((k for k in c if re.search(r, k)), None)
        if hit: cat[name] += own[i]; break
    else: cat["other: " + re.sub(r"\(in.*", "", c[0])[:60]] += own[i]
    inner[" < ".join(re.sub(r" \(in .*?\)", "", k)[:48] for k in c[:3])] += own[i]
print("samples", total)
for k, v in cat.most_common(24): print(f"{100*v/total:5.1f}%  {k}")
print("--- innermost"); 
for k, v in inner.most_common(16): print(f"{100*v/total:5.1f}%  {k}")
print("--- by line, for frames matching LINES")
import os
pat = os.environ.get("LINES_OF")
if pat:
    ln = collections.Counter()
    for i, n in enumerate(nodes):
        if own[i] <= 0: continue
        c = chain(i)
        if "thread_start" not in "\n".join(c): continue
        h = next((k for k in c if re.search(pat, k)), None)
        if h: ln[re.search(r"\(([\w.]+:\d+)\)", h).group(1) if re.search(r"\(([\w.]+:\d+)\)", h) else h[:40]] += own[i]
    for k, v in ln.most_common(14): print(f"{100*v/total:5.1f}%  {k}")
