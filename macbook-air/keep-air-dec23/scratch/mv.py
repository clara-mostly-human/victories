# mv.py TABLE.. : is the move the table likes better really better? by the turns with every move played (same attack, other move)
import json,sys,math,collections
S='/private/tmp/claude-502/s/621602841417/scratchpad/mt/'
T=[json.loads(l) for l in open(S+'turns.jsonl')]
D={'N':(0,-1),'S':(0,1),'E':(1,0),'W':(-1,0),'NE':(1,-1),'NW':(-1,-1),'SE':(1,1),'SW':(-1,1)}
half=None
names=sys.argv[1:]
if names[0] in('choose','held'): half=names.pop(0)
V={n:[json.loads(l) for l in open(S+n+'.txt')] for n in names}
def go(s):
    if s=='stand': return (0,0,False)
    k,d=s.split()[:2]; return (*D[d],k=='dash')
FI={None:0,'ranged':1,'repulsor':2,'frostburst':3}
def vals(row):
    r=row if row and isinstance(row[0],list) and (not row[0] or isinstance(row[0][0],list)) else [row]*4
    return [{(a,b,bool(c)):x for a,b,c,x in q} for q in r]
def dashof(u): d=u['dash']; return 0 if d==0 else 1 if d<=6 else 2
kinds={'their push waits 4+':lambda t:t['them']['attacks'][2]>3,'our push waits 4+':lambda t:t['us']['attacks'][2]>3,'both dashes ready':lambda t:dashof(t['us'])==0 and dashof(t['them'])==0,'ours gone':lambda t:t['us']['dash']>0,'ours gone, 1-6':lambda t:0<t['us']['dash']<=6,'ours gone, 7+':lambda t:t['us']['dash']>6,'theirs gone only':lambda t:t['us']['dash']==0 and t['them']['dash']>0}
def dist(t): return max(abs(t['us']['at'][i]-t['them']['at'][i]) for i in (0,1))
def run(name,sel,k):
    # sums by game for the error; within a group about its mean
    sxy=sxx=syy=0; by=collections.defaultdict(lambda:[0,0]); n=0; pick=[0,0,0]; g=0
    pk=collections.defaultdict(list)
    for t,row in zip(T,V[name]):
        if half and t['half']!=half: continue
        if 'layers' in t['then'] and k>2: continue
        if t['us']['power'] or t['them']['power'] or not row or row==[[],[],[],[]] or not sel(t): continue
        val=vals(row)
        groups=collections.defaultdict(list)
        for w in t['ways']:
            if w['kind']!='way': continue
            x=val[FI[w['attack']]].get(go(w['go']))
            if x is None or w['net'][k] is None: continue
            groups[json.dumps(w['attack'])].append((x,w['net'][k]))
        for v in groups.values():
            if len(v)<2: continue
            mx=sum(a for a,_ in v)/len(v); my=sum(b for _,b in v)/len(v)
            a=sum((x-mx)*(y-my) for x,y in v); b=sum((x-mx)**2 for x,_ in v)
            sxy+=a; sxx+=b; syy+=sum((y-my)**2 for _,y in v); by[t['game']][0]+=a; by[t['game']][1]+=b
            best=max(v)[1]; pk[t['game']].append((best-my,max(y for _,y in v)-my)); g+=1; n+=len(v)
    if not sxx: return 'none'
    s=sxy/sxx; e=math.sqrt(sum((a-s*b)**2 for a,b in by.values()))/sxx
    allp=[x for v in pk.values() for x in v]; m=sum(x for x,_ in allp)/len(allp); top=sum(y for _,y in allp)/len(allp)
    em=math.sqrt(sum(sum(x-m for x,_ in v)**2 for v in pk.values()))/len(allp)
    return f'{g:5d} groups {n:6d} moves; a hp more by the table: {s:+.2f} (+-{e:.2f}); goes along {sxy/math.sqrt(sxx*syy):+.3f}; its pick {m:+.2f} (+-{em:.2f}) hp over the mean move, the best there {top:+.1f}'
if __name__=='__main__':
    for kn,sel in kinds.items():
        print(kn)
        for k,tk in ((2,12),(3,24)):
            for n in names: print(f'   {tk:2d} ticks {n:6s}',run(n,sel,k))
