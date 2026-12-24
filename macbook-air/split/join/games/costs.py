# python3 -I costs.py FILE...: what the turns really sent in ladder games against songbird give up exactly over 5 ticks (ours, songbird's),
# and for ours that the solver would refuse, what the forms play instead and what it is worth with songbird's real answer
import json,sys,random,collections
C=[];P=[]
for f in sys.argv[1:]:
    for l in open(f):
        if not l.endswith('}\n'): continue
        q=json.loads(l); (C if 'cost' in q else P).append(q)
random.seed(1)
def boot(by,fn,n=2000):
    k=list(by); out=[]
    for _ in range(n):
        out.append(fn([v for g in random.choices(k,k=len(k)) for v in by[g]]))
    out.sort(); return out[int(.025*n)],out[int(.975*n)]
mean=lambda v:sum(v)/max(1,len(v))
games={q['game'] for q in C}
print(f'{len(C)} turns in sight of {len(games)} games')
ok=[q for q in C if q['cost'][0] and q['cost'][1]]; print(f'  solved for both within the time: {len(ok)}')
for name,z in (('ours',0),('songbird',1)):
    for what,fn in (('hp given up over 4 ticks',lambda q:q['cost'][z][0]),('hp given up over 5 ticks',lambda q:q['cost'][z][1]),('share of 8 hp or more over both 4 and 5',lambda q:100.*(min(q['cost'][z])>=8))):
        by=collections.defaultdict(list)
        for q in ok: by[q['game']].append(fn(q))
        v=[a for l in by.values() for a in l]; lo,hi=boot(by,mean); print(f'  {name}: {what} {mean(v):.2f} [{lo:.2f}, {hi:.2f}]')
P=[p for p in P if p.get('was') and p['was'].get('real')]
print(f'{len(P)} turns of ours the solver refuses, weighed')
if P:
    nb=len(P[0]['books'])
    def gain(what,i,p,k=None):
        b,w=p['books'][i],p['was']
        if what=='value': return b['worth']-w['worth']
        n=min(len(b['real']),len(w['real']),k or 99); return b['real'][n-1]-w['real'][n-1]
    for i in range(nb):
        for what in ('value','hp'):
            by=collections.defaultdict(list)
            for p in P: by[p['game']].append(gain(what,i,p))
            v=[a for l in by.values() for a in l]; lo,hi=boot(by,mean)
            print(f"  book {i} in place of the turn sent, {'value' if what=='value' else 'hp lead after songbird`s real answer'}: {mean(v):+.4f} [{lo:+.4f}, {hi:+.4f}] a refused turn; plays the turn sent on {sum(p['books'][i]['turn']==p['sent'] for p in P)}")
    if nb>1:
        for what in ('value','hp'):
            by=collections.defaultdict(list)
            for p in P: by[p['game']].append(gain(what,1,p)-gain(what,0,p))
            v=[a for l in by.values() for a in l]; lo,hi=boot(by,mean); print(f'  book 1 against book 0, {what}: {mean(v):+.4f} [{lo:+.4f}, {hi:+.4f}]')
