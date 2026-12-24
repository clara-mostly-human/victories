import json,sys
def load(f):
    out={}
    for l in open(f):
        try: d=json.loads(l)
        except: continue
        out[(d['g'],d['t'],d['x'])]=d
    return out
ref=load('../cpu.jsonl'); new=load(sys.argv[1])
same=diff=skip=0; ex=[]; ones=ones_new=0
def worths(d):
    rows=[r for r in d.get('rows',[]) if isinstance(r,dict) and r.get('d')]
    if any(r.get('stopped') for r in rows) or d.get('stopped'): return None
    return {r['d']:r.get('worth') for r in rows}
for d in new.values():
    for r in d.get('rows',[]):
        if isinstance(r,dict): ones+=r.get('ones',0) or 0; ones_new+=r.get('ones_new',0) or 0
for k in ref:
    if k not in new: continue
    a,b=worths(ref[k]),worths(new[k])
    if a is None or b is None or set(a)!=set(b): skip+=1; continue
    if all(a[t] is not None and b[t] is not None and abs(a[t]-b[t])<=1e-3 for t in a): same+=1
    else:
        diff+=1
        if len(ex)<5: ex.append((k,a,b))
print(f'{sys.argv[1]}: in both {sum(1 for k in ref if k in new)}, same {same}, differ {diff}, skipped (stopped/missing depth) {skip}; ones {ones} ones_new {ones_new}')
for e in ex: print(e)
