# worth of a turn with the frost ready (F) less without (N), by how the other one stands. args: answers.. ; KEYS from fr/*.keys and throws.json
import json,sys,collections,glob,statistics as st
K={}
for p in glob.glob('fr/fr7?.keys'):
    for l in open(p): v=json.loads(l); K[v['id']]=v['f']
for m,x in json.load(open('fr/throws.json')).items():
    for y in x: K[y[2]['id']]=y[2]['f']; K[y[3]['id']]=y[3]['f']
W=collections.defaultdict(dict); T=[]; nf=collections.Counter(); O={}
for p in sys.argv[1:]:
    for l in open(p):
        v=json.loads(l); r={x['d']:x for x in v['rows'] if 'worth' in x and x['worth'] is not None}; W[v['g'][:-1]][v['g'][-1]]={d:x['worth'] for d,x in r.items()}
        T.append(sum(x['secs'] for x in v['rows'][-1:])); O[v['g']]=r[max(r)]['ours'] if r else None
D=collections.defaultdict(list); c=collections.Counter()
for g,x in W.items():
    if len(x)<2 or g+'F' not in K: continue
    a,b=K[g+'F']; k='we held' if a[3] else 'they: '+('just dashed' if b[3]==1 else 'stunned' if b[3]==2 else 'dash 7+' if b[6]>6 else 'dash 1-6' if b[6] else 'dash ready')
    if 7 not in x['F'] or 7 not in x['N']: c[k,'open']+=1; continue
    D[k].append((x['F'][7],x['N'][7],x['F'].get(3,0),g))
for k,L in sorted(D.items()):
    print(f"{k}: {len(L)} (open {c[k,'open']}), worth with {st.mean(x[0] for x in L):.1f} without {st.mean(x[1] for x in L):.1f}; frost adds 5+ in {sum(x[0]-x[1]>=5 for x in L)/len(L):.0%}, 2+ in {sum(x[0]-x[1]>=2 for x in L)/len(L):.0%}; worth 5+ {sum(x[0]>=5 for x in L)/len(L):.0%}, of these under 5 at 3 ticks {sum(x[0]>=5 and x[2]<5 for x in L)/len(L):.0%}")
T.sort(); print(len(T),'solves, secs of the last tick: middle',round(T[len(T)//2],1),'90%',round(T[int(len(T)*.9)],1))
json.dump({k:sorted(L,reverse=True) for k,L in D.items()},open('fr/an.json','w'))
