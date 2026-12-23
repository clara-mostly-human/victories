# winning positions of another map by placement, those no known setup covers yet, for reduceq.py. args: MAP least OUT answers.. ; KNOWN=files of setups
import sys
from mk import *; import patterns as pt, os, glob
M,TH,OUT=sys.argv[1],float(sys.argv[2]),sys.argv[3]; N=5; W={}
K={}
for l in open(f'keys-{os.environ.get("SET","")}{M}.jsonl'):
    v=json.loads(l); K[v['id']]=tuple(v['k'])
wide=0
for p in sys.argv[4:]:
    for l in open(p):
        try: v=json.loads(l)
        except: continue
        if 'rows' in v:
            r=[x['worth'] for x in v['rows'] if x.get('d')==3 and 'worth' in x]
            if r: W[K[v['g']]]=r[0]
        elif v.get('d')==3:
            if v['hi']-v['lo']>.3: wide+=1; continue
            W[K[v.get('g') or v['game']]]=(v['lo']+v['hi'])/2
P=collections.defaultdict(list)
for p in os.environ.get('KNOWN','').split():
    for l in open(p):
        b=json.loads(l)
        if 'stat' in b: continue
        for q in ([b] if 'me' in b else [{'pl':b['pl'],'me':o[0],'th':o[1],'w':o[2]} for o in b['ok']]):
            if q['w']>=TH-.15: P[tuple(q['pl'])].append(q)
T,H,E=load(f'ticks-{os.environ.get("SET","")}{M}.jsonl'); cnt=collections.Counter()
for v in T.values():
    a,b=v['f']; cnt[key(a,b,N)]+=1; cnt[key(b,a,N)]+=1
PL=collections.defaultdict(dict); win=cov=wt=ct=0
for k,w in W.items():
    f=fighters(k,N); k2=key(f[1],f[0],N)
    for kk,ww in ((k,w),(k2,-w)):
        pl,me,th=pt.split(kk,3); q=(tuple(me),tuple(th)); c=max(cnt[kk],1)
        if ww>=TH-.1:
            win+=1; wt+=c
            if any(pt.inside(me,th,b['me'],b['th']) for b in P.get(pl,())): cov+=1; ct+=c; continue
        x=PL[pl].get(q)
        if x: x[0]+=c*max(ww,0)
        else: PL[pl][q]=[c*max(ww,0),me,th,round(ww,3)]
n=m=0
with open(OUT,'w') as o:
    for pl,L in sorted(PL.items()):
        L=list(L.values()); z=sum(x[3]>=TH-.1 for x in L)
        if z: n+=z; m+=1; o.write(json.dumps({'pl':pl,'L':L,'win':z})+'\n')
print(M,len(W),'solved,',wide,'left open;',win,'winning, known setups cover %.1f%% of them, %.1f%% of the turns;'%(100*cov/max(1,win),100*ct/max(1,wt)),n,'left on',m,'placements')
