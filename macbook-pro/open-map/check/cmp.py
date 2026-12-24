import json,sys
def load(p):
    d={}
    for l in open(p):
        r=json.loads(l); rows={q['d']:q for q in r['rows'] if 'd' in q}
        d[(r['g'],r['t'],r['x'])]=({k:v.get('worth') for k,v in rows.items()}, any(v.get('stopped') for v in rows.values()))
    return d
a,b=load(sys.argv[1]),load(sys.argv[2]); same=diff=cut=0; big=0
for k in a.keys()&b.keys():
    if a[k][1] or b[k][1]: cut+=1; continue
    for d in range(1,6):
        x,y=a[k][0].get(d),b[k][0].get(d)
        if x is None or y is None: continue
        big=max(big,abs(x-y))
        if abs(x-y)>0.001: diff+=1; print(k,d,x,y)
        else: same+=1
print('positions in both',len(a.keys()&b.keys()),'worths same',same,'different',diff,'over budget in either',cut,'largest gap',big)
