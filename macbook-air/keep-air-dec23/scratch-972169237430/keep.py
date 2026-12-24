import json,os,subprocess,re,collections
exec(open('/private/tmp/claude-502/s/972169237430/scratchpad/cmp.py').read().split("G=collections")[0])
n=0
def clone(a,b):
    global n
    os.makedirs(os.path.dirname(b),exist_ok=True)
    if not os.path.exists(b): subprocess.run(['cp','-c',a,b],check=True); n+=1
for name,p in json.load(open('out/az_here.json')).items():
    if name.startswith('pillars-21-g'): clone(p,'az/pillars-21/'+name)
amb=0; rel=collections.defaultdict(list); tot=0; keep=collections.defaultdict(lambda:[0,0]); out=open('out/shared_can_go.txt','w')
for p,(s,c) in sorted(F.items()):
    if re.match(r'columns-21-g\d+\.az',p):
        amb+=len(set(here[s]))!=1; clone(here[s][0],'az/columns-21/'+p)
    if p.startswith('lessons/'):
        a=p.split('/')
        if s in here and s>200000: rel['/'.join(a[1:3])].append(a[3][:-3]); tot+=s; out.write(p+'\n'); clone(here[s][0],'az/'+p)
        else: keep[a[1]][0]+=1; keep[a[1]][1]+=s
print('cloned',n,'ambiguous',amb,'lessons here MB',tot/1e6)
for k,v in rel.items(): print(k+':',' '.join(v))
print({k:(v[0],round(v[1]/1e6,1)) for k,v in keep.items()})
