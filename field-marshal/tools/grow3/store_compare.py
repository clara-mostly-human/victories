import json,sys,statistics
def load(p):
    out={}
    for l in open(p):
        j=json.loads(l); d={}
        for r in j['rows']:
            if 'd' in r and 'worth' in r: d[r['d']]=r
        out[(j['g'],j['t'])]=d
    return out
base=load(sys.argv[1])
for p in sys.argv[2:]:
    o=load(p); n=bad=0; worst=0; sp={}; deep_b=[]; deep_o=[]; hits={}; nodes={}
    for k in base:
        if k not in o: continue
        deep_b.append(max(base[k]) if base[k] else 0); deep_o.append(max(o[k]) if o[k] else 0)
        for d in base[k]:
            if d in o[k]:
                n+=1; g=abs(base[k][d]['worth']-o[k][d]['worth']); worst=max(worst,g)
                if g>2e-3:
                    bad+=1
                    if bad<=5: print('   differs',k,'depth',d,base[k][d]['worth'],o[k][d]['worth'])
                # cumulative time to depth d
                tb=sum(base[k][x]['secs'] for x in base[k] if x<=d); to=sum(o[k][x]['secs'] for x in o[k] if x<=d)
                if tb>0.05: sp.setdefault(d,[]).append(tb/max(to,1e-3))
                nodes.setdefault(d,[]).append((base[k][d]['nodes'], o[k][d]['nodes'], o[k][d].get('store_hits',0), o[k][d].get('fold_hits',0)))
    print(p.split('/')[-1],': compared',n,'position-depths, worth differs in',bad,'(largest gap %.5f)'%worst)
    print('   deepest finished: base mean %.2f, this mean %.2f; 4 ticks finished %d v %d of %d'%(statistics.mean(deep_b),statistics.mean(deep_o),sum(1 for x in deep_b if x>=4),sum(1 for x in deep_o if x>=4),len(deep_b)))
    for d in sorted(sp):
        v=sorted(sp[d]); nb=sum(x[0] for x in nodes[d]); no=sum(x[1] for x in nodes[d])
        print('   depth',d,'n',len(v),'time ratio median %.2f (quartiles %.2f, %.2f)'%(v[len(v)//2],v[len(v)//4],v[3*len(v)//4]),'situations solved at that depth step: base',nb,'this',no)
