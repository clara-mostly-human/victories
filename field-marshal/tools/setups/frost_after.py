# real frost windows: hp swing over the next 7 and 15 ticks by what was done on the first turn. args: ticks..
import json,sys,collections,math
D=collections.defaultdict(list)
def game(T,H):
    if not T: return
    last=max(T)
    for s in (0,1):
        on=False
        for t in sorted(T):
            v=T[t]; a,b=v['f'][s],v['f'][1-s]
            if a[3]!=0: continue
            w=v.get('saw') and a[9]==0 and max(abs(a[0]-b[0]),abs(a[1]-b[1]))<=7 and (b[3]>0 or b[6]>=7)
            if w and not on and t+15<=last:
                u=v['u'][s]
                if len(u)>3 and u[1]==3: d=max(abs(u[2]-b[0]),abs(u[3]-b[1])); k=f'thrown, aim {min(d,3)} from it'
                else: k='not thrown: '+{0:'nothing',1:'shot',2:'?2',4:'push'}.get(u[1] if len(u)>1 else 0,'other')
                sw=[sum((h['hp'] if h['on']!=s+1 else -h['hp']) for h in H if t<h['hit']<=t+n) for n in (7,15)]; D[k].append((*sw,any(h['what']=='frost' and h['by']==s+1 and h['at']==t for h in H)))
            on=bool(w)
cur=None; T={}; H=[]
for p in sys.argv[1:]:
    for l in open(p):
        v=json.loads(l)
        if v['g']!=cur: game(T,H); cur=v['g']; T={}; H=[]
        if 'f' in v: T[v['t']]=v
        elif 'what' in v and v.get('on'): H.append(v)
game(T,H)
A=[x for L in D.values() for x in L]
for k,L in sorted(D.items(),key=lambda x:-len(x[1]))+[('all',A)]:
    n=len(L); m=[sum(x[i] for x in L)/n for i in (0,1)]; e=[(sum((x[i]-m[i])**2 for x in L)/n/n)**.5*1.96 for i in (0,1)]
    print(f"{k}: {n}, swing after 7 ticks {m[0]:+.1f} ±{e[0]:.1f}, after 15 {m[1]:+.1f} ±{e[1]:.1f}, frost hit {sum(x[2] for x in L)/n:.0%}")
