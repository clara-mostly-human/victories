import json,glob,collections,os,re,sys
S=os.path.dirname(os.path.abspath(__file__)); K=os.path.expanduser('~/Projects/victris/movement-data/kit11')
T=collections.defaultdict(dict)
for l in open(S+'/ledger.jsonl'):
    d=json.loads(l); T[d['game']][d['tick']]=d
R={}
for f in glob.glob(K+'/records/*'):
    g=int(re.search(r'(7\d\d\d)-',f).group(1)); R[g]={json.loads(x)['tick']:json.loads(x) for x in open(f) if x.strip()}
def cheb(a,b): return max(abs(a[0]-b[0]),abs(a[1]-b[1]))
tot=[collections.Counter(),collections.Counter()]
rec=[collections.Counter(),collections.Counter()]
n=collections.Counter()
for g,t in sorted(T.items()):
    s=[collections.Counter(),collections.Counter()]
    for k,d in t.items():
        r=k in R[g]; n[r]+=1
        for i,q in enumerate(('we took','they took')):
            for a,b in d[q].items(): s[i][a]+=b; tot[i][a]+=b; rec[i][(r,a)]+=b
    print(g,len(t),'recorded',len(R[g]),'we',dict(s[0]),'they',dict(s[1]))
print('a game: we',{k:v/10 for k,v in tot[0].items()},'they',{k:v/10 for k,v in tot[1].items()})
print(n); print('by recorded: we',dict(rec[0]),'they',dict(rec[1]))
print('--- ticks with no record')
c=collections.Counter(); h=collections.Counter()
for g,t in sorted(T.items()):
    for k,d in sorted(t.items()):
        if k in R[g]: continue
        st=all(t.get(k+j,{}).get(q,{}).get('at')==d[q]['at'] for j in range(-3,4) for q in ('us','them') if k+j in t)
        key=('standoff' if st else 'moving about','we shoot' if d['us']['did'] else '-','we move' if d['us']['go'] else 'still', 'they shoot' if d['them']['did'] else '-')
        c[key]+=1; h[key]+=sum(d['they took'].values())
for k,v in c.most_common(): print(v,h[k],k)
print('--- their hits on us in ticks with no record')
for g,t in sorted(T.items()):
    for k,d in sorted(t.items()):
        if k in R[g] or not d['they took']: continue
        print(g,k,d['they took'],'us',d['us']['at'],'go',d['us']['go'],'did',d['us']['did'],d['us']['waits'],'them',d['them']['at'],d['them']['waits'],'records near',[j for j in range(k-4,k+4) if j in R[g]])
