import json,os,collections
exec(open(os.path.dirname(os.path.abspath(__file__))+'/ledger.py').read().split("tot=[")[0].replace('__file__',repr(os.path.abspath(__file__))))
def key(w): return (w['go'],w['attack'])
n=0; gap=collections.Counter(); rows=[]
for g,t in sorted(T.items()):
    for k,r in sorted(R[g].items()):
        p=[w for w in r['ways'] if key(w)==(r['played']['go'],r['played']['attack'])]
        best=r['ways'][0]
        w=p[0] if p else None
        took=[sum(sum(t[j][q].values()) for j in range(k,k+8) if j in t) for q in ('we took','they took')]
        gap['played best' if w is best else 'played another' if w else 'not in the list']+=1
        any_start=[x for x in r['ways'] if x['start']]
        gap['a start in the list']+=bool(any_start); gap['played a start']+=bool(w and w['start'])
        if w and w['start']: print(g,k,key(w),'ours %.1f theirs %.1f tactics %.1f total %.1f'%(w['ours'],w['theirs'],w['tactics'],w['total']),'really in 8:',took)
print(gap)
print(R[7001][4]['ways'][0]); print(json.dumps(R[7001][3]['ways'][:3]))
print({k for g in R for r in R[g].values() for w in r['ways'] for k in w})
