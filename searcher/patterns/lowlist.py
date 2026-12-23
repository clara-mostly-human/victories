# lowlist.py: positions in sight with little hp left and not yet decided, for a key of their own: of our games against today's bot and of the ladder's
import json,glob,os,random,collections,tarfile,numpy as np
random.seed(5); L=[]; files={}
for n in ('x','w','g','z0'):
    R=collections.defaultdict(dict)
    for l in open(f'end/{n}/hits.out'):
        if l[0]!='{': continue
        j=json.loads(l)
        if 'k' in j: R[j['g']][j['tick']]=j
    for p in sorted(glob.glob(f'end/{n}/rep/*')):
        g=os.path.basename(p)[:-6]; r=R.get(g)
        if not r: continue
        h=json.loads(open(p).readline()); a=[b['name'] for b in h['bots']].index('A'); last=-99; k=0; ts=[t for t in sorted(r) if t+3<=max(r)]
        off=random.randrange(4)
        for t in ts[off:]:
            s=r[t]['side']; u,v=s[a]['hp'],s[1-a]['hp']
            if s[a]['sees'] and min(u,v)<=36 and max(u,v)<=72 and s[a]['wait'][0]<=1 and t-last>=7 and k<5 and not(n in('g','z0') and t<400):
                m=f'{n}-{g}.jsonl'; files[m]=p; L.append((n,m,t,a)); last=t; k+=1
ours=len(L)
# the ladder's: rows of games4 (game, tick, two sides in turn)
W=90; a=np.memmap('/dev/shm/games4.f32',dtype=np.float32,mode='r'); a=a[:len(a)//W*W].reshape(-1,W); u=np.asarray(a[:,4+31]);v=np.asarray(a[:,4+41]); ok=np.where((np.minimum(u,v)<=36)&(np.maximum(u,v)<=72)&(np.asarray(a[:,4+25])<=1)&(np.asarray(a[:,4+32])==0)&(np.minimum(u,v)>0))[0]
G=open('key/pat/games.list').read().split('\n'); rnd=np.random.default_rng(3); had=set()
for i in rnd.permutation(ok):
    g=int(a[i,0])
    if g in had: continue
    had.add(g); p=G[g]; m=os.path.basename(p); files[m]=p; L.append(('ladder',m,int(a[i,1]),int(i%2)))
    if len(had)>=700: break
print(ours,'of ours,',len(L)-ours,'of the ladder;',collections.Counter(x[0] for x in L))
random.shuffle(L); open('key/low.list','w').write(''.join('%s\t%s\t%d\t%d\n'%x for x in L))
json.dump(files,open('key/low.files','w'))
