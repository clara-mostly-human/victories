# lowdo.py NAME..: in sight, what each side does with much hp (both over 60) and with little (both at most 40): how often a ready weapon is used, hits, distance, dash ready, moves; and hp lost a tick
import json,sys,glob,os,collections
def ch(a,b): return max(abs(a[0]-b[0]),abs(a[1]-b[1]))
C=collections.defaultdict(collections.Counter)
for n in sys.argv[1:]:
    R=collections.defaultdict(dict);H=collections.defaultdict(list)
    for l in open(f'end/{n}/hits.out'):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
        else: H[j['g']].append(j)
    for p in glob.glob(f'end/{n}/rep/*'):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        h=json.loads(open(p).readline()); a=[b['name'] for b in h['bots']].index('A'); cls={}
        for t in r:
            s=r[t]['side']; hp=[s[0]['hp'],s[1]['hp']]; c='much' if min(hp)>60 else 'little' if max(hp)<=40 else 'they little' if s[1-a]['hp']<=40 and s[a]['hp']>40 else 'we little' if s[a]['hp']<=40 and s[1-a]['hp']>40 else None
            if n in('g','z0') and t<400: c=None
            cls[t]=c
            if not c: continue
            for w,i in(('we',a),('they',1-a)):
                k=C[c,w]; k['ticks']+=1
                if not s[i]['sees']: k['hidden']+=1; k['h dash']+=s[i]['go']>8; k['h gun']+=s[i]['fires']==1; continue
                k['seen']+=1; q=s[i]['wait']; k['dist']+=ch(s[0]['pos'],s[1]['pos']); k['dash ready']+=q[1]==0
                k['dash']+=s[i]['go']>8 and q[1]==0; 
                for nm,ix,f in(('gun',3,1),('push',4,2),('frost',5,0)): k[nm+' ready']+=q[ix]==0; k[nm]+=s[i]['fires']==f
                k['step ready']+=q[0]==0; k['step']+=q[0]==0 and 0<s[i]['go']<9
        for x in H[g]:
            c=cls.get(x['tick'])
            if c: C[c,'we' if x['v']==a else 'they']['lost '+x['by']]+=x['hp']
for c in('much','they little','we little','little'):
    print(c)
    for w in('we','they'):
        k=C[c,w]; s=max(k['seen'],1); print('   %-4s %5d ticks, in sight %.0f%%, apart %.1f, dash ready %.0f%% used %.1f%% | of ready: gun %.0f%%, push %.0f%%, frost %.0f%%, step %.0f%% | hp lost in 100 ticks:'%(w,k['ticks'],100*k['seen']/k['ticks'],k['dist']/s,100*k['dash ready']/s,100*k['dash']/max(k['dash ready'],1),100*k['gun']/max(k['gun ready'],1),100*k['push']/max(k['push ready'],1),100*k['frost']/max(k['frost ready'],1),100*k['step']/max(k['step ready'],1)),{x[5:]:round(100*v/k['ticks'],1) for x,v in sorted(k.items()) if x.startswith('lost')},'all %.1f'%(100*sum(v for x,v in k.items() if x.startswith('lost'))/k['ticks']))
