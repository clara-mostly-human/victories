# the turns after a straight frost of songbird and of us in a window, columns, 420 songbird games: first position (7 ticks), then each next one with the frost lying there. args: N SEED
import json,random,subprocess,sys,collections,os
W=json.load(open('fr/who-columns-21.json')); n,seed=int(sys.argv[1]),int(sys.argv[2]); random.seed(seed); T=collections.defaultdict(dict)
for l in open('ticks.jsonl'):
    v=json.loads(l)
    if 'f' in v and v['g'] in W: T[v['g']][v['t']]=v
L=collections.defaultdict(list)
for g,D in T.items():
    for s in (0,1):
        on=False
        for t in sorted(D):
            v=D[t]; a,b=v['f'][s],v['f'][1-s]
            if a[3]!=0: continue
            w=v.get('saw') and a[9]==0 and max(abs(a[0]-b[0]),abs(a[1]-b[1]))<=7 and (b[3]>0 or b[6]>=7); u=v['u'][s]
            if w and not on and len(u)>3 and u[1]==3 and t+7 in D: L[W[g][s]].append((g,t,s,u[2],u[3]))
            on=bool(w)
print({k:len(x) for k,x in L.items()}); K=[]; M=[]
for k,x in L.items():
    for g,t,s,ax,ay in random.sample(x,n):
        for i in range(0,6):
            v=T[g].get(t+i)
            if not v or i and not any(z[0]==s and z[1:3]==[ax,ay] for z in v['ice']): break
            a,b=list(v['f'][s]),list(v['f'][1-s]); hp=(a[2],b[2]); a[2]=b[2]=100
            K.append({'id':f'{g}.{t}.{s}.{i}','f':[a,b]}); M.append({'g':f'{g}.{t}.{s}.{i}','who':k,'aim':[ax,ay],'left':[z[3] for z in v['ice'] if z[0]==s and z[1:3]==[ax,ay]][:1],'air':v['air'],'f':v['f'],'s':s,'u':v['u'],'hp':hp,'i':i})
S=subprocess.run([os.environ.get('HITREAD','hitread'),'--clean','--map','columns-21'],input='\n'.join(map(json.dumps,K))+'\n',capture_output=True,text=True,check=True).stdout.splitlines(); assert len(S)==len(K)
O={d:open(f'fr/ice{d}.sit','w') for d in range(1,8)}
for l,m in zip(S,M):
    v=json.loads(l); st=v['state']; k=st['tick']
    if m['i']:
        left=m['left'][0]; st['areas']=[{"attack":"frostburst","damage":14,"explodes_tick":k+left,"id":1,"launched_tick":k+left-6,"origin":m['f'][m['s']][:2],"owner":1,"pos":m['aim'],"radius":1,"slow":2}]
        m['d']=left+1
    else: m['d']=7
    O[m['d']].write(json.dumps(v)+'\n')
json.dump(M,open('fr/ice.meta','w')); print(len(M),collections.Counter(m['d'] for m in M),M[1]['left'],M[0]['d'])
