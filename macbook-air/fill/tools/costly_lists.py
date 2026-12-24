import json, sys
# costly_lists.py COSTLY.txt LAST MODE OUT jsonl...: MODE rest = lines 1..LAST not done; stopped = lines 1..LAST whose newest answer is "stopped"
costly, last, mode, out = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
order = [l for l in open(costly) if l.strip()][:last]
st = {}
for f in sys.argv[5:]:
    for l in open(f):
        try: o = json.loads(l)
        except Exception: continue
        st[(o['g'], str(o['real_turn']['tick']))] = any(r.get('stopped') for r in o.get('rows') or [])
key = lambda l: tuple(l.split()[:2])
if mode == 'rest': sel = [l for l in order if key(l) not in st]
else: sel = [l for l in order if st.get(key(l)) is True]
open(out, 'w').writelines(sel)
print(len(sel), mode, 'lines of 1..%d ->' % last, out)
