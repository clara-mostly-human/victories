import json,collections,statistics as st
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
import sqlite3
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
V={(m,b):v for m,b,v in c.execute('select match_id,bot,version from matches')}
mean=lambda v: st.mean(v) if v else float('nan')
G=[]
for l in open(S+'padtrace.jsonl'):
    d=json.loads(l); j=d['bots'].index('songbirdx_com'); d['o']=1-j; d['id']=d['file'].split('/')[-1][:-6]; d['v']=d['bots'][1-j]+' '+str(V.get((d['id'],d['bots'][1-j]))); G.append(d)
H=lambda d,t,i: d['rows'][t][i] if t<len(d['rows']) else d['end'][i]
for m in ('arena-21','columns-21','pillars-21'):
    X=[d for d in G if d['map']==m]
    print('=====',m,len(X))
    dd=lambda d,i: next((t for t,w in d['dashes'] if w==i),None)
    print(' first dash, median tick: ours',st.median([dd(d,d['o']) or 999 for d in X]),'theirs',st.median([dd(d,1-d['o']) or 999 for d in X]))
    for t in (5,10,15,19,20):
        print(' tick',t,'steps to the nearer pad: ours %.1f theirs %.1f; to the other pad ours %.1f theirs %.1f; on a pad ours %d theirs %d; dash ready ours %d theirs %d'%tuple(f([ (min if k<1 else max)(d['rows'][t][4+(d['o'] if w else 1-d['o'])]) for d in X]) for k in (0,1) for w in (1,0) for f in (mean,))[:4]+(sum(min(d['rows'][t][4+d['o']])==0 for d in X),sum(min(d['rows'][t][5-d['o']])==0 for d in X),sum(d['rows'][t][2+d['o']]==0 for d in X),sum(d['rows'][t][3-d['o']]==0 for d in X))) if False else print(' tick',t,'nearest pad ours %.1f theirs %.1f'%(mean([min(d['rows'][t][4+d['o']]) for d in X]),mean([min(d['rows'][t][5-d['o']]) for d in X])),'| standing on one: ours',sum(min(d['rows'][t][4+d['o']])==0 for d in X),'theirs',sum(min(d['rows'][t][5-d['o']])==0 for d in X),'| dash ready ours',sum(d['rows'][t][2+d['o']]==0 for d in X),'theirs',sum(d['rows'][t][3-d['o']]==0 for d in X))
    K=collections.defaultdict(list)
    for d in X:
        x=[(t,w==d['o']) for t,w,p in d['took'] if t<200]; op={}
        for t,w,p in d['took']: op.setdefault(p,(t,w==d['o']))
        n=sum(v[1] for v in op.values()); K['ours %d theirs %d'%(n,len(op)-n)].append((d,op))
    for k,v in sorted(K.items()):
        L=lambda t:[H(d,t,d['o'])-H(d,t,1-d['o']) for d,_ in v]
        print(' opening pads',k,'games',len(v),'wins',sum(d['winner']==d['o']+1 for d,_ in v),'| hp lead at tick 20 %.0f, 50 %.0f, 80 %.0f'%tuple(mean(L(t)) for t in(20,50,80)),'| ticks',[sorted((t,'us' if u else 'them') for t,u in op.values()) for _,op in v][:12])
    # what a pad brings: shots and damage of the taker and of the other in the 50 ticks of the buff
    for who in (True,False):
        R=[]
        for d in X:
            for t,w,p in d['took']:
                if (w==d['o'])!=who: continue
                a=lambda L,i:[e for e in L if t<=e[0]<t+50 and e[1]==i]
                R.append((len(a(d['fired'],w)),sum(e[2] for e in a(d['hits'],w)),len(a(d['hits'],w)),sum(e[2] for e in a(d['hits'],1-w)),min([t2-t for t2,w2 in d['fired'] if w2==w and t2>=t],default=99)))
        print('  50 ticks after',('our' if who else 'their'),'pads (%d): shots %.1f, hits %.1f, damage dealt %.1f, damage taken %.1f, first shot after %.0f ticks'%((len(R),)+tuple(mean([r[i] for r in R]) for i in (0,2,1,3))+(st.median([r[4] for r in R]),)))
v=collections.defaultdict(collections.Counter)
for d in G:
    op={}
    for t,w,p in d['took']: op.setdefault(p,w==d['o'])
    v[d['v']][sum(op.values()),len(op)-sum(op.values())]+=1
for k in sorted(v): print(k,dict(v[k]))
