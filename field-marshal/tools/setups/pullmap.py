import subprocess,json,collections,sys,gzip,os
R=os.environ.get('REPO','.'); M=sys.argv[1]; D=os.environ.get('GAMES','games')+f'/{M}'; os.makedirs(D,exist_ok=True)
t=subprocess.run(['git','-C',R,'show','origin/corpus:index.jsonl'],capture_output=True,text=True).stdout
tree={l.split('/')[-1].split('.')[0]:l for l in subprocess.run(['git','-C',R,'ls-tree','-r','--name-only','origin/corpus'],capture_output=True,text=True).stdout.splitlines() if l.endswith('.gz')}
OURS={'foot-soldier','field-marshal','quarter-master','spy-master','shock-trooper'}
A=[];G=collections.defaultdict(list); maps=collections.Counter()
for l in t.splitlines():
    v=json.loads(l); maps[v['map']]+=1
    if v['map']!=M or v['id'] not in tree or v['started']<'2026-11-26': continue
    n=[b['name'] for b in v['bots']]
    if 'songbirdx_com' in n and OURS&set(n): A.append((v['started'],v['id']))
    else:
        for b in v['bots']:
            if b['name'] in OURS or b['name']=='songbirdx_com': G[(b['name'],b['version'])].append((v['started'],v['id']))
A=sorted(A)[-420:]; S={'songbird v us':[x[1] for x in A]}; print(maps); print(M,len(A),'songbird games from',A[0][0],'to',A[-1][0])
for k,n in ((('shock-trooper','v16'),60),(('foot-soldier','v30'),60),(('foot-soldier','v29'),60),(('field-marshal','v10'),60)): S['/'.join(k)]=[x[1] for x in sorted(G[k])[-n:]]
sb=sorted(x for k,L in G.items() if k[0]=='songbirdx_com' for x in L)[-60:]; S['songbirdx_com/others']=[x[1] for x in sb]
print({k:len(v) for k,v in S.items()}); json.dump(S,open(f'groups-{M}.json','w'))
want={i for v in S.values() for i in v}
p=subprocess.Popen(['git','-C',R,'cat-file','--batch'],stdin=subprocess.PIPE,stdout=subprocess.PIPE)
for i in sorted(want):
    p.stdin.write(f'origin/corpus:{tree[i]}\n'.encode()); p.stdin.flush(); h=p.stdout.readline().split(); d=p.stdout.read(int(h[2])); p.stdout.read(1)
    open(f'{D}/{i}.jsonl','wb').write(gzip.decompress(d))
print(len(want),'games')
