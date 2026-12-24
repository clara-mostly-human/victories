# python3 -I weigh.py FILE: what margins.rs found, by depth and margin
import re,sys,math,collections,ast
rows=[]; n=0; end=0
for l in open(sys.argv[1]):
    if l.startswith('END'): end+=1; continue
    if not l.startswith('AT'): continue
    p=[x.strip() for x in l.split('|')]; n+=1
    cost=ast.literal_eval(p[1]); ms=ast.literal_eval(p[2])
    d=dict(cost=cost,ms=ms,map=p[0].split()[4])
    if len(p)>4 and p[3].startswith('SEARCH'):
        q=p[3].split(); d['ev']=float(q[2]); d['share']=float(q[3])
        for w in p[4].split():
            dd,m,t,v=w.split(':'); d[(int(dd),float(m))]=(int(t),float(v))
    rows.append(d)
print(n,'positions,',end,'games broken off;','solved for 3, 4, 5 ticks:',[sum(len(r['cost'])>k for r in rows) for k in range(3)])
for dd in (3,4,5):
    ok=[r for r in rows if len(r['cost'])>dd-3]
    for m in (1.0,2.0,4.0,8.0,16.0):
        x=[r[(dd,m)][1]-r['ev'] for r in ok if (dd,m) in r and 'ev' in r]
        if not x: continue
        mean=sum(x)/len(x); sd=math.sqrt(sum((v-mean)**2 for v in x)/max(1,len(x)-1)); se=sd/math.sqrt(len(x))
        print(f'{dd} ticks, refused from {m:g} hp: {len(x)} of {len(ok)} turns ({len(x)/len(ok):.0%}); the turn played instead is worth {mean:+.4f} +- {1.96*se:.4f} more; better in {sum(v>0.002 for v in x)}, worse in {sum(v<-0.002 for v in x)}; a turn overall {sum(x)/len(ok):+.5f}')
# refused at 3 ticks but standing at 5
a=[r for r in rows if len(r['cost'])==3 and r['cost'][0]>=2]; b=[r for r in a if r['cost'][2]<2]
print(f'refused at 2 hp over 3 ticks: {len(a)}, of them standing over 5: {len(b)}')
