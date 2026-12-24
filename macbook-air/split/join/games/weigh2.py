# python3 -I weigh2.py FILE...: what margins found (both formats): the turn played instead, by rule. A rule: which depths speak, which price, from how many hp
import sys,math,re,ast
rows=[]
for f in sys.argv[1:]:
    for l in open(f):
        if not l.startswith('AT'): continue
        p=[x.strip() for x in l.split('|')]; h=p[0].split()
        lists=[ast.literal_eval(x) for x in re.findall(r'\[[^\]]*\]',p[1])]; ms=[ast.literal_eval(x) for x in re.findall(r'\[[^\]]*\]',p[2])]
        d=dict(id=h[1:4],map=h[4],hp=h[5:7],one=lists[0],hard=lists[1] if len(lists)>1 else None,ms=ms,pick={})
        if len(p)>4 and p[3].startswith('SEARCH'):
            q=p[3].split(); d['turn']=q[1]; d['ev']=float(q[2]); d['share']=float(q[3])
            for w in p[4].split():
                a=w.split(':'); d['pick'][(int(a[0]),float(a[1]))]=(':'.join(a[2:-1]),float(a[-1]))
        rows.append(d)
print(len(rows),'positions; solved for 3, 4, 5 ticks:',[sum(len(r['one'])>k for r in rows) for k in range(3)],'; hard:',[sum(bool(r['hard']) and len(r['hard'])>k for r in rows) for k in range(3)])
def out(name,x,n):
    if not n: return
    if not x: print(f'{name}: 0 of {n}'); return
    m=sum(x)/len(x); se=math.sqrt(sum((v-m)**2 for v in x)/max(1,len(x)-1)/len(x)); y=sorted(x)
    print(f'{name}: {len(x)} of {n} ({len(x)/n:.0%}); instead {m:+.4f} +- {1.96*se:.4f}, middle one {y[len(y)//2]:+.4f}, better {sum(v>.002 for v in x)}, worse {sum(v<-.002 for v in x)}; a turn {sum(x)/n:+.5f}')
for kind,add in (('one',0),('hard',10)):
    for dd in (3,4,5):
        ok=[r for r in rows if r[kind] and len(r[kind])>dd-3]
        for m in (2.0,4.0,8.0,16.0): out(f'{kind} {dd} ticks from {m:g} hp',[r['pick'][(dd+add,m)][1]-r['ev'] for r in ok if (dd+add,m) in r['pick']],len(ok))
# the deepest of 4 and 5 ticks that got done speaks
ok=[r for r in rows if len(r['one'])>1]
for m in (2.0,4.0,8.0,16.0): out(f'deepest from 4 on, from {m:g} hp',[r['pick'][(2+len(r["one"]),m)][1]-r['ev'] for r in ok if (2+len(r['one']),m) in r['pick']],len(ok))
for m in (2.0,4.0,8.0,16.0): out(f'at every depth from 4 on, from {m:g} hp',[r['pick'][(2+len(r["one"]),m)][1]-r['ev'] for r in ok if all((k,m) in r['pick'] for k in range(4,3+len(r['one'])))],len(ok))
if '-v' in sys.argv or len(rows)<0:
    pass
print('the largest differences:')
for r in sorted((r for r in rows if r['pick']),key=lambda r:-max(abs(v[1]-r['ev']) for v in r['pick'].values()))[:14]:
    print('  ',*r['id'],r['map'],'hp',*r['hp'],'one',r['one'],'hard',r['hard'],r['turn'],f"{r['ev']:+.3f} share {r['share']}",sorted({(v[0],round(v[1]-r['ev'],3)) for v in r['pick'].values()}))
