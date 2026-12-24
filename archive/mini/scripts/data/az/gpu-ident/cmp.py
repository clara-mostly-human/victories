import json,sys
def load(f):
    out={}
    for l in open(f):
        try: d=json.loads(l)
        except: continue
        out[(d['g'],d['t'],d.get('x'))]=d
    return out
def strip(o):
    if isinstance(o,dict): return {k:strip(v) for k,v in o.items() if k not in ('secs',)}
    if isinstance(o,list): return [strip(v) for v in o]
    return o
a=load(sys.argv[1]); b=load(sys.argv[2])
same=diff=0; ex=[]
for k in sorted(set(a)|set(b)):
    if k not in a or k not in b: diff+=1; ex.append((k,'missing')); continue
    if strip(a[k])==strip(b[k]): same+=1
    else:
        diff+=1
        if len(ex)<5:
            ra,rb=strip(a[k]),strip(b[k])
            ks=[]
            for i,(x,y) in enumerate(zip(ra.get('rows',[]),rb.get('rows',[]))):
                ks+= [(i,kk,x.get(kk),y.get(kk)) for kk in set(x)|set(y) if x.get(kk)!=y.get(kk)]
            ex.append((k,ks[:8]))
def secs(d): return sum(r.get('secs',0) for x in d.values() for r in x.get('rows',[]) if isinstance(r,dict))
print('positions',len(a),len(b),'same',same,'differ',diff)
print('secs total',round(secs(a),1),round(secs(b),1))
for e in ex: print(e)
