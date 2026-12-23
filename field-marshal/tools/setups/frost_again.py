# kinds whose F or N ran out of time: once more with 900 s, one job for 6 positions. args: MAP LETTER FIRST-NUMBER answers..
import json,sys,os
M,T,first=sys.argv[1],sys.argv[2],int(sys.argv[3]); A={}; done=set()
S={}
for p in sys.argv[4:]:
    for l in open(p):
        v=json.loads(l); r=[x for x in v['rows'] if x.get('d')==7 and x.get('worth') is not None]; A[v['g']]=bool(r)
sit={}
import glob
for p in glob.glob(f'qjobs/a--00setfr9{T}-*.q'):
    for l in open(p).read().splitlines()[1:]: sit[json.loads(l)['g']]=l
old=set(open(f'fr/heavy{T}.sent').read().split()) if os.path.exists(f'fr/heavy{T}.sent') else set()
L=[]; n=0
for l in open(f'fr/fr9{T}.kinds'):
    k=json.loads(l)
    for x in 'FN':
        g=k['id']+x
        if A.get(g) is False and g not in old: L.append(g); n+=k['n']
h=open(f'qjobs/a--00setfr9{T}-0000.q').readline(); import re
h=re.sub('--budget [0-9]+','--budget 900',h); h=h if '--values' in h else h.replace('--ties 0','--ties 0 --values 0')
for j in range(0,len(L),6): open(f'qjobs/a--00setfr9{T}h-{first+j//6:04d}.q','w').write(h+'\n'.join(sit[g] for g in L[j:j+6])+'\n'); print(f'a--00setfr9{T}h-{first+j//6:04d}')
open(f'fr/heavy{T}.sent','a').write('\n'.join(L)+'\n'); print(len(L),'positions of',n,'real turns',file=sys.stderr); print(h[:200],file=sys.stderr)
