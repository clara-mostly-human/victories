import csv,collections,sys
W='data/az/scratch-unlisted'
sets=[('v songbird (our games)','sb'),('v sonbirdx_com_easy, arena','easy'),('self-play: nightly arena cycle 1 gen 5 (n4 v n4)','self-nightly-g5'),('self-play: arena-w gen 1 (live wide net n0 v n0)','self-aw-g1')]
def band(d): d=int(d); return '1-2' if d<=2 else '3-4' if d<=4 else '5-6' if d<=6 else '7+'
def stp(c): c=int(c); return 'ready' if c==0 else 'next' if c==1 else '2+'
for title,f in sets:
    A=[r for r in csv.DictReader(open(f'{W}/{f}.csv')) if r['kind']=='shot' and r['dist']=='0' and (f not in('sb','easy') or True)]
    if f in ('sb','easy'): A=[r for r in A if r['map']=='arena-21'] if f=='sb' else A
    T=[r for r in csv.DictReader(open(f'{W}/{f}-ticks.csv'))]
    if f=='sb': T=[r for r in T if r['map']=='arena-21']
    ng=len({r['g'] for r in T})
    sides=('them','us') if f in ('sb','easy') else ('pooled',)
    def side(r): return r['side'] if f in ('sb','easy') else 'pooled'
    print(f"\n=== {title}: {ng} games{' (arena only)' if f=='sb' else ''}")
    # shots at own tile: distance x target step; side = shooter
    cell=collections.defaultdict(collections.Counter)
    for r in A:
        d=max(abs(int(r['sx'])-int(r['vx'])),abs(int(r['sy'])-int(r['vy'])))
        k=(band(d),stp(r['cd_move'])); s=side(r); c=cell[k]; c[s,'n']+=1; c[s,'h']+=int(r['hit']); c[s,'d']+=int(r['dmg'])
    # exposure: target ticks idle in sight at that distance and step state (side = the TARGET in ticks; shooter is the other)
    ex=collections.Counter()
    for r in T:
        if r['sees']!='1' or r['state']!='Idle': continue
        shooter = ('us' if r['side']=='them' else 'them') if f in ('sb','easy') else 'pooled'
        ex[(band(r['dist']),stp(r['cd_move'])),shooter]+=1
    hdr='   '.join(f"{('songbird' if s=='them' and f=='sb' else 'easy' if s=='them' else 'us' if s=='us' else 'both seats')+' shooting':>36}" for s in sides)
    print(f"  dist step-of-target | {hdr}")
    print(f"                      | " + '   '.join(f"{'target ticks/g  shots/g   hit%   hp/g':>36}" for s in sides))
    for k in sorted(cell, key=lambda k:(['1-2','3-4','5-6','7+'].index(k[0]),['ready','next','2+'].index(k[1]))):
        c=cell[k]
        row='   '.join(f"{ex[k,s]/ng/ (2 if s=='pooled' else 1):10.1f} {c[s,'n']/ng/(2 if s=='pooled' else 1):9.2f} {100*c[s,'h']/max(1,c[s,'n']):6.1f}% {c[s,'d']/ng/(2 if s=='pooled' else 1):6.1f}" for s in sides)
        print(f"  {k[0]:4} {k[1]:6}       | {row}")
    # standing still
    st=collections.Counter()
    for r in T:
        if r['sees']=='1' and band(r['dist'])=='3-4' and r['ogun_ready']=='1' and r['state']=='Idle':
            s=r['side'] if f in ('sb','easy') else 'pooled'
            st[s,'n']+=1; st[s,'stay']+=(r['act']=='stay')
            if r['cd_move']=='0': st[s,'nr']+=1; st[s,'stayr']+=(r['act']=='stay')
    for s in (('us','them') if f in ('sb','easy') else ('pooled',)):
        who={'us':'us','them':'songbird' if f=='sb' else 'easy','pooled':'each fighter'}[s]
        print(f"  standing still (no step, no dash) at 3-4 tiles in sight, other's gun ready: {who} {100*st[s,'stay']/max(1,st[s,'n']):.1f}% of {st[s,'n']/ng/(2 if s=='pooled' else 1):.1f} ticks a game; with own step ready {100*st[s,'stayr']/max(1,st[s,'nr']):.1f}% of {st[s,'nr']/ng/(2 if s=='pooled' else 1):.1f}")
