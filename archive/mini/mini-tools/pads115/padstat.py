import json,collections,statistics as st
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
OUR=('spy-master','shock-trooper','quarter-master')
G=[]
for l in open(S+'padtrace.jsonl'):
    d=json.loads(l); j=d['bots'].index('songbirdx_com'); d['o']=1-j; d['g']='quarter' if d['bots'][1-j]=='quarter-master' else 'gpu'; d['win']=d['winner']==2-j; G.append(d)
mean=lambda v: st.mean(v) if v else float('nan')
med=lambda v: st.median(v) if v else float('nan')
def hp(d,t,i): return d['rows'][t][i] if t<len(d['rows']) else d['end'][i]
E=[]
for d in G:
    o=d['o']; T=d['took']; n=len(d['rows'])
    first=min([t for t,_,_ in T],default=None)
    for k,(t,w,p) in enumerate(T):
        # the tick it appeared: the last row before t in which it was not there
        a=t
        while a>0 and d['rows'][a][7][p]==-1: a-=1
        a+= d['rows'][a][7][p]!=-1
        r=d['rows'][t]; ld=r[o]-r[1-o]
        def snap(x):
            x=max(0,x); q=d['rows'][x]; oth=q[4+(o)][p],q[4+(1-o)][p]
            return dict(our=oth[0],their=oth[1],odash=q[2+o]==0,tdash=q[2+1-o]==0,sees=q[6])
        end=min(t+30,n)
        sw=(hp(d,end,w)-hp(d,t,w))-(hp(d,end,1-w)-hp(d,t,1-w))
        dealt=0
        E.append(dict(map=d['map'],g=d['g'],bot=d['bots'][o],t=t,a=a,ours=w==o,first=t==first,k=k,lead=ld,app=snap(a-15),take=snap(t-15),swing=sw,win=d['win'],full=t+30<=n,p=p,game=d['file'][-22:-6]))
json.dump(E,open(S+'padevents.json','w'))
print('games',len(G),'power pads taken',len(E))
for m in ('arena-21','columns-21','pillars-21'):
    print('=====',m,'games',sum(d['map']==m for d in G))
    # first pads of the game: the two that appear at tick 20
    M=[e for e in E if e['map']==m]
    A=[e for e in M if e['a']==20]
    print(' pads there at tick 20: ours',sum(e['ours'] for e in A),'theirs',sum(not e['ours'] for e in A),'median tick ours',med([e['t'] for e in A if e['ours']]),'theirs',med([e['t'] for e in A if not e['ours']]))
    f=collections.Counter()
    for d in G:
        if d['map']!=m: continue
        x=[w==d['o'] for t,w,p in d['took'] if d['rows'][max(0,t)][7][p]==-1 and t>=20 and all(d['rows'][q][7][p]==-1 for q in range(20,t+1))]
        f[(sum(x),len(x)-sum(x))]+=1
    print(' (ours, theirs) of the two opening pads, games:',dict(f))
    F=[e for e in M if e['first']]
    print(' first pickup: ours',sum(e['ours'] for e in F),'theirs',sum(not e['ours'] for e in F),'ticks ours',sorted(e['t'] for e in F if e['ours'])[:40],'theirs',sorted(e['t'] for e in F if not e['ours'])[:60],'lead when ours %.0f when theirs %.0f'%(mean([e['lead'] for e in F if e['ours']]),mean([e['lead'] for e in F if not e['ours']])))
    L=[e for e in M if not e['first']]; C=[e for e in L if abs(e['lead'])<=15]
    print(' later: ours',sum(e['ours'] for e in L),'theirs',sum(not e['ours'] for e in L),'; with the lead within 15: ours',sum(e['ours'] for e in C),'theirs',sum(not e['ours'] for e in C),'; we ahead by more',sum(e['ours'] for e in L if e['lead']>15),sum(not e['ours'] for e in L if e['lead']>15),'; we behind by more',sum(e['ours'] for e in L if e['lead']<-15),sum(not e['ours'] for e in L if e['lead']<-15))
    for nm,Q in (('first',F),('later, lead within 15',C)):
        for who in (True,False):
            V=[e for e in Q if e['ours']==who]
            if not V: continue
            for w in ('app','take'):
                print('  %s, taken by %s (%d), 15 ticks before it %s: steps ours %.1f theirs %.1f, dash ready ours %d%% theirs %d%%, in sight %d%%, ours nearer or level %d%%, wait from appearing to taking %.0f'%(nm,'us' if who else 'them',len(V),'appeared' if w=='app' else 'was taken',mean([e[w]['our'] for e in V]),mean([e[w]['their'] for e in V]),100*mean([e[w]['odash'] for e in V]),100*mean([e[w]['tdash'] for e in V]),100*mean([e[w]['sees'] for e in V]),100*mean([e[w]['our']<=e[w]['their'] for e in V]),med([e['t']-e['a'] for e in V])))
    for nm,V in (('ours',[e for e in M if e['ours']]),('theirs',[e for e in M if not e['ours']]),('ours, lead within 15',[e for e in M if e['ours'] and abs(e['lead'])<=15]),('theirs, lead within 15',[e for e in M if not e['ours'] and abs(e['lead'])<=15])):
        v=[e['swing'] for e in V]; print('  hp swing for the taker in 30 ticks,',nm,len(v),'mean %.1f'%mean(v),'+-%.1f'%(1.96*st.stdev(v)/len(v)**.5 if len(v)>1 else 0))
