# setups in the form agreed with the movement map. args: MAP LEAST OUT, then results of the boiling down (boxes) and of the spreading ({"pl","ok"})
import sys,json,hashlib,collections
MAP,least,out=sys.argv[1],float(sys.argv[2]),sys.argv[3]; ANY=8; N=3; up=lambda v:N if v>=N else v
P=collections.defaultdict(dict); SAME={}
def same(v): return SAME.setdefault(v,v)
for p in sys.argv[4:]:
    for l in open(p):
        b=json.loads(l)
        if 'stat' in b: continue
        L=[(b['me'],b['th'],b['w'],b['ours'])] if 'me' in b else [(o[0],o[1],o[2],o[3]) for o in b['ok']]
        for m,t,w,u in L:
            if w>=least-0.1: P[tuple(b['pl'])][(same(tuple(m)),same(tuple(t)))]=(w,same(json.dumps(u)))
def no_harder(a,b):
    (me,th),(m2,t2)=a,b
    return me[1]<=m2[1] and th[1]>=t2[1] and all(me[i]<=m2[i] and th[i]>=t2[i] for i in range(2,7)) and me[7]>=m2[7] and th[7]<=t2[7]
rows=[]; drop=0; places=len(P)
def keep(r): rows.append((-r['gain'],r['id'],json.dumps(r,separators=(',',':')),r['net']<r['gain'],len(r['moves'])==1))   # as text at once: 2 million of these as objects are 8 GB
while P:
    pl,D=P.popitem()
    ks=list(D)
    for q in ks:
        w,u=D[q]
        # another one that asks no more of us and gives as much makes it needless
        if any(o is not q and D[o][0]>=w-0.05 and no_harder(q,o) and not (no_harder(o,q) and D[o][0]<=w) for o in ks): drop+=1; continue
        m,t=q; y,x,y2,x2=pl
        r={'id':hashlib.sha1(json.dumps([pl,m,t]).encode()).hexdigest()[:10],'me':[x,y],'them':[x2,y2],
           'me_step':[0,9 if m[2]>=N else m[2]],'me_dash':[0,(11 if m[1] else 10) if m[3]>=N else m[3]],'them_step':[up(t[2]),9],'them_dash':[up(t[3]),11],
           'needs':{'gun':None if m[4]>=N else m[4],'push':None if m[5]>=N else m[5],'frost':None if m[6]>=N else m[6],'power':m[7]>0},
           'theirs':{'gun':up(t[4]) or None,'push':up(t[5]) or None,'frost':up(t[6]) or None},
           'gain':round(w,2),'ticks':N,'spends':[n for n,i in (('dash',3),('gun',4),('push',5),('frost',6)) if m[i]<N],
           'moves':[[p,{k:v for k,v in z.items() if k!='tick'}] for z,p in json.loads(u)]}
        r['net']=round(r['gain']-(11 if 'dash' in r['spends'] and 'push' in r['spends'] else 0),2)
        # (1 or 2: it may still last that many ticks; written as none)
        if t[7]<60: r['them_no_power']=True
        if m[7]: r['power_least']=min(m[7],N)
        if m[1]: r['me_blocked']=m[1]
        if t[1]:
            r['them_blocked']=up(t[1])
            if t[1]==1 and not m[1]:
                # just dashed: the movement map holds that as a dash wait of 11
                z=dict(r); z['id']+='d'; z['them_dash']=[11,11]; keep(z)
            r['stunned']=True
        elif m[1]: r['stunned']=True
        keep(r)
rows.sort()
seen=set(); n=twice=both=single=0
with open(out+'.part','w') as o:
    for g,i,l,b,s in rows:
        k=hashlib.md5(l[l.index(',"me":'):].encode()).digest()   # two sets of waits can read the same once written
        if k in seen: twice+=1; continue
        seen.add(k); o.write(l+'\n'); n+=1; both+=b; single+=s
import os; os.replace(out+'.part',out)
print(MAP,n,'lines on',places,'placements;',drop,'needless dropped; need both dash and push %.0f%%'%(100*both/n),'; one turn does it %.0f%%'%(100*single/n),os.path.getsize(out)//1000000,'MB')
