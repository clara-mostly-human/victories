# play.py pick N SEED FILE | play.py look TAG : random positions from play that the CPU has solved (seven/seven-air-1908.jsonl), and the waves' answers against its
import json,sys,random,re
b='/Users/me/Projects/victris/race/'
W={}
for l in open(b+'seven/seven-air-1908.jsonl'):
    j=json.loads(l); W[(j['g'],j['t'],j['x'])]={r['d']:r['worth'] for r in j['rows'] if r.get('worth') is not None}
F={(j['g'],j['t'],j['x']) for j in map(json.loads,open(b+'fixed/fixed60.jsonl'))}
if sys.argv[1]=='pick':
    k=sorted(x for x in W if x not in F and 4 in W[x]); random.Random(int(sys.argv[3])).shuffle(k)
    open(sys.argv[4],'w').write(''.join('%s %d seat%d\n'%x for x in k[:int(sys.argv[2])])); print(len(k),'to pick from')
else:
    n={}; bad=[]
    for l in open(b+'runs/pl_%s.jsonl'%sys.argv[2]):
        j=json.loads(l); w=W.get((j['g'],j['t'],j['x']),{}).get(j['d']); c=n.setdefault(j['d'],[0,0,0,0])
        c[0]+=1
        if w is None: continue
        c[1]+=1; e=0.01*(1+0.8*(j['d']-2)); off=max(j['lo']-w,w-j['hi']); c[2]+=j['hi']-j['lo']<=2*e+1e-6
        if off>0.003: c[3]+=1; bad.append((off,j['d'],j['g'],j['t'],j['x'],w,j['lo'],j['hi']))
    for d in sorted(n): print('%d ticks: %d positions, %d the CPU has solved, %d of those solved in waves, %d wrong'%(d,*n[d]))
    for x in sorted(bad,reverse=True)[:12]: print(*x)
