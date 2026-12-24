# both-sum.py CSV..: where the time of a search with GPU and Neural Engine goes, from trace's record of every batch
import sys, csv, statistics as st
F=lambda r,k: float(r[k])
def union(v):
    v=sorted(v); out=[]
    for a,b in v:
        if b<=a: continue
        if out and a<=out[-1][1]: out[-1][1]=max(out[-1][1],b)
        else: out.append([a,b])
    return out
def clip(v,a,b): return [(max(x,a),min(y,b)) for x,y in v if y>a and x<b]
def length(u): return sum(b-a for a,b in u)
def inter(u,v):
    i=j=0; s=0
    while i<len(u) and j<len(v):
        a,b=max(u[i][0],v[j][0]),min(u[i][1],v[j][1]); s+=max(0,b-a)
        if u[i][1]<v[j][1]: i+=1
        else: j+=1
    return s
def holes(u,a,b):
    o=[]; t=a
    for x,y in u:
        if x>t: o.append([t,x])
        t=max(t,y)
    if b>t: o.append([t,b])
    return o
med=lambda v: st.median(v)*1e6 if v else float('nan')
for p in sys.argv[1:]:
    rows=list(csv.DictReader(open(p))); print('=====',p.split('/')[-1])
    for way in dict.fromkeys(r['way'] for r in rows):
        R=[r for r in rows if r['way']==way]; ticks=sorted({int(r['tick']) for r in R}); A={}
        def add(k,v): A[k]=A.get(k,0)+v/len(ticks)
        hold=[[],[]]; life=[[],[]]; full=[]
        for t in ticks:
            B=[r for r in R if int(r['tick'])==t]; a,b=F(B[0],'begun'),F(B[0],'ended'); W=b-a
            add('lines',F(B[0],'lines')); add('batches',len(B)); add('n',sum(F(r,'n') for r in B)/len(B)); add('W',W)
            for k in ('idle','walk','settle','pick','start'): add(k,F(B[0],k)/W*100)
            g=[(F(r,'g1s'),F(r,'g1e')) for r in B]+[(F(r,'g2s'),F(r,'g2e')) for r in B if r['kind'][0]=='1']
            G=union(clip(g,a,b)); N=union(clip([(F(r,'ne0'),F(r,'ne1')) for r in B if r['kind'][0]=='1'],a,b))
            add('gpu',length(G)/W*100); add('ne',length(N)/W*100); add('both',inter(G,N)/W*100)
            H=holes(G,a,b); left=H
            E=[r for r in B if r['kind'][0]=='1']
            for name,v in (('ne works',[(F(r,'ne0'),F(r,'ne1')) for r in E]),('thread wakes',[(F(r,'g1e'),F(r,'ne0')) for r in E]),('GPU told, not begun',[(F(r,'ne1'),F(r,'g2s')) for r in E]),
                           ('handed over, not begun',[(F(r,'sub1'),F(r,'g1s')) for r in B]),('core writes a hand-over',[(F(r,'sub0'),F(r,'sub1')) for r in B])):
                u=union(clip(v,a,b)); add('hole: '+name,inter(left,u)/W*100)
                n=[]; j=0
                for x,y in left:
                    c=x
                    while j<len(u) and u[j][1]<=x: j+=1
                    for i in range(j,len(u)):
                        q,z=u[i]
                        if q>=y: break
                        if z<=c: continue
                        if q>c: n.append([c,q])
                        c=max(c,z)
                    if c<y: n.append([c,y])
                left=n
            add('hole: rest',length(left)/W*100); add('holes',length(H)/W*100)
            ready=0
            for r in sorted(B,key=lambda r:F(r,'sub0')):
                e=F(r,'g2e'); k=int(r['kind'][0]); hold[k].append(max(0,ready-e)); ready=max(ready,e); life[k].append(F(r,'seen')-F(r,'sub0'))
        print(f"{way}: {A['lines']:.0f} lines a move, {A['batches']:.0f} batches of {A['n']:.0f}; GPU busy {A['gpu']:.0f}%, Neural Engine {A['ne']:.0f}%, both at once {A['both']:.0f}%; core: waits {A['idle']:.0f}%, walks {A['walk']:.0f}, settles {A['settle']:.0f}, picks {A['pick']:.0f}, hands over {A['start']:.0f}")
        print('    GPU stands still %.0f%%: '%A['holes']+', '.join(f"{k[6:]} {A[k]:.0f}" for k in A if k.startswith('hole: ')))
        for k in (0,1):
            B=[r for r in R if int(r['kind'][0])==k and F(r,'seen')>0]
            if not B: continue
            d=lambda x,y:[F(r,y)-F(r,x) for r in B]
            if k==0: s=f"write {med(d('sub0','sub1')):.0f}, to the GPU's start {med(d('sub1','g1s')):.0f}, GPU {med(d('g1s','g1e')):.0f}, until seen {med(d('g1e','seen')):.0f}"
            else: s=f"write {med(d('sub0','sub1')):.0f}, to the GPU's start {med(d('sub1','g1s')):.0f}, GPU before {med(d('g1s','g1e')):.0f}, thread wakes {med(d('g1e','wake')):.0f}, waits for the other thread {med(d('wake','ne0')):.0f}, Neural Engine {med(d('ne0','ne1')):.0f}, to the GPU again {med(d('ne1','g2s')):.0f}, GPU after {med(d('g2s','g2e')):.0f}, until seen {med(d('g2e','seen')):.0f}"
            h=hold[k]; print(f"    {'with the Neural Engine' if k else 'GPU only'}, {len(B)//len(ticks)} a move, median us: {s}; in all {med(life[k]):.0f}; done but behind an older batch: {100*sum(x>5e-6 for x in h)/len(h):.0f}% of them, {1e6*sum(h)/len(h):.0f} us on average")
