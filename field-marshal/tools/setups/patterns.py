# boxes -> setups by shape: the same tiles apart (turned or mirrored in any way), the same needs, the same gain
import sys
import json,collections
ANY=8
def syms():
    r=[]
    for sx in (1,-1):
        for sy in (1,-1):
            for sw in (0,1): r.append((sx,sy,sw))
    return r
SY=syms()
def turn(d,s):
    x,y=d[0]*s[0],d[1]*s[1]
    return (y,x) if s[2] else (x,y)
def shape(b):
    y,x,y2,x2=b['pl']; d=(x2-x,y2-y)
    o=min(turn(d,s) for s in SY)
    return (o,tuple(b['me']),tuple(b['th']),int(b['w']+0.5))
def inside(me,th,bme,bth):
    if me[1]>bme[1] or th[1]<bth[1]: return False
    for i in range(2,7):
        if me[i]>bme[i] or th[i]<bth[i]: return False
    return me[7]>=bme[7] and th[7]<=bth[7]
def load_boxes(p):
    B=[json.loads(l) for l in open(p)]; P=collections.defaultdict(list)
    for i,b in enumerate(B): b['i']=i; P[tuple(b['pl'])].append(b)
    return B,P
def clip(v,N): return ANY if v>=N else v
def split(k,N):
    f=lambda q:[0,clip(q[1]+1,N) if q[0] else 0]+[clip(v,N) for v in q[2:7]]+[0 if q[7]==0 else (60 if q[7]>=N else q[7])]
    return tuple(k[:4]),f(k[4:12]),f(k[12:20])
def find(P,k,N,want=None):
    pl,me,th=split(k,N); best=None
    for b in P.get(pl,()):
        if inside(me,th,b['me'],b['th']) and (best is None or b['w']>best['w']): best=b
    return best
def words(b,N=3):
    n=['','','step','dash','gun','push','frost']; m=[];t=[]
    if b['me'][1]: m.append(f"we can't act for {b['me'][1]}")
    for i in range(2,7):
        v=b['me'][i]
        if v<ANY: m.append(n[i]+(' ready' if v==0 else f' within {v}'))
    if b['me'][7]: m.append('power-up')
    if b['th'][1]: t.append(f"can't act for {b['th'][1] if b['th'][1]<ANY else str(N)+'+'}")
    for i in range(2,7):
        v=b['th'][i]
        if v>0: t.append('no '+n[i]+(f' for {v}' if v<ANY else f' for {N}+'))
    if b['th'][7]==0: t.append('no power-up')
    return ', '.join(m)+' | '+', '.join(t)
