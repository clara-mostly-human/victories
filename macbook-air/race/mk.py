import json,random,statistics,os
L=[json.loads(l) for l in open('seven/seven-air-1615.jsonl')]
have={l.strip().split('/')[-1][:-6] for l in open('seven/list.txt')}
S={}
for f in ('seven/air2.list',):
    for l in open(f):
        for w in l.split()[4:] if not l.split()[3].startswith('g') else l.split()[3:]:
            a=w.split(',')
            if len(a)==3: S[(a[0],int(a[1]))]=a[2]
P=[(j['g'],j['t']) for j in L if j['g'] in have]
print(len(L),len(P),len(set(P)),'with seat',sum(p in S for p in P))
P=sorted(set(P)); random.Random(5).shuffle(P)
for n in (256,1024):
    open('mix%d.ticks'%n,'w').write(''.join('%s %d %s\n'%(g,t,S.get((g,t),'seat0')) for g,t in P[:n]))
by={(j['g'],j['t']):j for j in L}
for D in range(2,8):
    v=[r.get('secs') for p in P[:1024] for r in by[p]['rows'] if r['d']==D]; w=[x for x in v if x is not None]
    print(D,'rows',len(v),'with time',len(w),'mean',round(sum(w)/max(len(w),1),3),'median',round(statistics.median(w),4),'most',round(max(w),1))
