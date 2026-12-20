# kinds.py: the moments before a loss of lead in our games v songbird, grouped into kinds (coordinator Dec 20 03:49Z)
import csv,collections,hashlib,sys
K=sys.argv[1]; T=int(sys.argv[2]) if len(sys.argv)>2 else 10; GAP=20; H=20
games=collections.defaultdict(list)
for r in csv.DictReader(open(f'{K}/ticks.csv')):
    games[(r['file'],r['map'])].append(r)
def kind(r):
    d=int(r['dist']); band='d0-2' if d<=2 else 'd3-4' if d<=4 else 'd5-7' if d<=7 else 'd8+'
    p=lambda v: 0<int(v)<100000
    pw={(0,0):'pw-none',(1,0):'pw-us',(0,1):'pw-them',(1,1):'pw-both'}[(p(r['pow']),p(r['opow']))]
    gun='gun-'+('R' if r['gun']=='0' else 'S')+('R' if r['ogun']=='0' else 'S')
    if r['pad']=='-': pad='pad-none'
    else:
        a,b=int(r['pad_d']),int(r['pad_od']); who='us' if a<b else 'them' if b<a else 'tie'
        pad=f"{r['pad'].lower()}-{'up' if r['pad_in']=='0' else 'soon'}-{who}-nearer"
    return ' '.join([band,'seen' if r['sees']=='1' else 'hidden',pw,gun,pad])
mom=collections.defaultdict(list); base=collections.Counter(); mom4=collections.Counter(); tot=collections.Counter()
for (f,m),rows in games.items():
    rows.sort(key=lambda r:int(r['tick'])); L=[int(r['hp'])-int(r['ohp']) for r in rows]; n=len(rows); nxt=-1
    for i,r in enumerate(rows):
        if int(r['tick'])<5: continue
        j=min(i+H,n-1); drop=L[i]-L[j]; k=kind(r); base[(m,k)]+=1; tot[m]+=1
        if drop>=4: mom4[m]+=1
        if drop>=T and i>=nxt:
            mom[m].append((k,drop,f,int(r['tick']),dict(r))); nxt=i+GAP
out=open(f'{K}/kinds.txt','w'); pick=open(f'{K}/pick.txt','w'); idx=open(f'{K}/positions.csv','w'); idx.write('map,kind,set,file,tick,lead_drop,hp,ohp,dist\n')
held_of=lambda f: int(hashlib.sha1(f.encode()).hexdigest(),16)%2==1
for m in sorted(mom):
    ms=mom[m]; c=collections.Counter(k for k,*_ in ms); dsum=collections.defaultdict(int)
    for k,d,*_ in ms: dsum[k]+=d
    print(f"== {m}: {len({f for f,mm in games if mm==m})} games, {tot[m]} ticks; {len(ms)} moments with a lead drop of {T}+ hp in the next {H} ticks (first of each {GAP}-tick stretch); ticks with a drop of 4+: {mom4[m]}",file=out)
    print(f"{'#':>2} {'moments':>7} {'mean drop':>9} {'rate':>6}  kind (distance, sight, powered, guns ready us/them R=ready S=spent, nearest pad up or within 20 ticks)",file=out)
    for i,(k,n) in enumerate(c.most_common(10)):
        rate=n/base[(m,k)]
        print(f"{i+1:>2} {n:>7} {dsum[k]/n:>9.1f} {100*rate:>5.1f}%  {k}",file=out)
        sel=sorted([x for x in ms if x[0]==k], key=lambda x: hashlib.sha1(f"{x[2]}{x[3]}".encode()).hexdigest())[:30]
        for k2,d,f,t,r in sel:
            s='held' if held_of(f) else 'train'
            pick.write(f"{f} {t} {m}-{s}\n"); idx.write(f"{m},{k2},{s},{f.rsplit('/',1)[1]},{t},{d},{r['hp']},{r['ohp']},{r['dist']}\n")
    print(f"   rate = share of all ticks of that kind that start such a drop; top 10 cover {sum(n for _,n in c.most_common(10))} of {len(ms)} moments, {len(c)} kinds seen\n",file=out)
out.close(); print(open(f'{K}/kinds.txt').read())
