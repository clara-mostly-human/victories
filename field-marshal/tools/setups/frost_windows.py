# frost windows in real games: turns in a row where one can act with a frost ready, sees the other within 7, and the other has just dashed, is stunned or has 7+ ticks to its next dash.
# args: MAP ticks.. ; WHO=json {game:[name1,name2]} splits by name
import json,sys,collections,os
who=json.load(open(os.environ['WHO'])) if 'WHO' in os.environ else None
C=collections.defaultdict(collections.Counter); G=collections.Counter()
def game(g,T,H):
    for s in (0,1):
        n=who[g][s] if who and g in who else 'all'
        if who and g not in who: return
        G[n]+=1; on=False; c=C[n]
        for t in sorted(T):
            v=T[t]; a,b=v['f'][s],v['f'][1-s]
            if a[3]!=0: continue
            q=v.get('saw') and a[9]==0 and max(abs(a[0]-b[0]),abs(a[1]-b[1]))<=7
            w=q and (b[3]>0 or b[6]>=7); u=v['u'][s]; th=len(u)>3 and u[1]==3; hit=(s+1,t) in H
            if w and not on: c['windows']+=1; used=False
            if w: c['turns']+=1
            if th: c['thrown']+=1; c['hits']+=hit
            if w and th: c['thrown in a window']+=1; c['hits in a window']+=hit
            elif th: c['thrown, dash ready' if b[6]==0 else 'thrown, dash 1-6']+=1; c['hits, dash ready' if b[6]==0 else 'hits, dash 1-6']+=hit
            on=bool(w)
cur=None; T={}; H=set()
for p in sys.argv[2:]:
    for l in open(p):
        v=json.loads(l)
        if v['g']!=cur:
            if cur: game(cur,T,H)
            cur=v['g']; T={}; H=set()
        if 'f' in v: T[v['t']]=v
        elif v.get('what')=='frost': H.add((v['by'],v['at']))
game(cur,T,H)
for n,c in sorted(C.items(),key=lambda x:-G[x[0]])[:12]: print(sys.argv[1],n,G[n],'sides; a side a game:',{k:round(x/G[n],2) for k,x in c.items()})
