"""parts2.py SAMPLE BINARY [N]: the searching (main) thread's time by part of the work; inside each part by function, and by source line."""
import re,sys,collections,subprocess
txt=open(sys.argv[1]).read(); name=sys.argv[2].split('/')[-1]; N=int(sys.argv[3]) if len(sys.argv)>3 else 6
base=re.search(r'(0x[0-9a-f]+) - +0x[0-9a-f]+ \+?\S*'+re.escape(name),txt).group(1)
def plain(s):
    if not s.startswith('_R'): return s
    out=[]; i=2
    while i<len(s):
        m=re.match(r'(\d+)_?',s[i:])
        if m and int(m.group(1))>0:
            n=int(m.group(1)); j=i+len(m.group(1))
            if j<len(s) and s[j]=='_': j+=1
            if j+n<=len(s): out.append(s[j:j+n]); i=j+n; continue
        i+=1
    return '::'.join(x for x in out if not re.match(r'^(victris_engine|core|alloc|std)$',x))
rows=[]; on=False
for l in txt.split('\n'):
    if 'Total number in stack' in l or 'Sort by top' in l: break
    m=re.match(r'^([ +!:|]*)(\d+) (.*)',l)
    if not m: continue
    d,n,f=len(m.group(1)),int(m.group(2)),m.group(3)
    if 'Thread_' in f: on='main-thread' in f or 'Main Thread' in f
    if on: rows.append((d,n,f))
kids=[0]*len(rows); up=[None]*len(rows); st=[]
for i,(d,n,f) in enumerate(rows):
    while st and rows[st[-1]][0]>=d: st.pop()
    if st: kids[st[-1]]+=n; up[i]=st[-1]
    st.append(i)
adr=lambda f:(re.search(r'\[(0x[0-9a-f]+)',f) or [None,None])[1] if 'in '+name in f else None
ks=sorted({adr(f) for _,_,f in rows if adr(f)}); sym={}
for i in range(0,len(ks),400):
    out=subprocess.run(['atos','-o',sys.argv[2],'-l',base,'-i']+ks[i:i+400],capture_output=True,text=True).stdout.strip().split('\n\n')
    for k,o in zip(ks[i:i+400],out): sym[k]=[(plain(x.split(' (in ')[0]),(re.search(r'\(([^()]*:\d+)\)$',x) or [0,''])[1]) for x in o.split('\n')]
def chain(i):
    c=[]
    while i is not None:
        f=rows[i][2]; a=adr(f); c+=sym[a] if a else [(f.split('  ')[0],'')]; i=up[i]
    return c
RULES=[('choosing a turn',r'select'),('looking up the next position',r'hashbrown|KeyHasher|EquivalentyE'),('turn lists',r'lists_at|::lists$|turns_full|numbers'),('inputs',r'encode|fighter_inputs|threat_inputs'),('inputs copied to the GPU',r'GpuNet::Reader::put|::put$'),
 ('game step',r'step_impl|::step$'),('state copies to play from',r'state_at'),('taking lines back',r'take_back'),('results up the tree',r'report'),('new positions into the tree',r'::land$|::land'),('answers out of the batch',r'Batches::take'),('playing: the rest',r'Batches::play'),('handing over',r'GpuNet.*::go|gpunet_go|Batches::(send|close|count)'),('walk down: the rest',r'descend'),('making room, moving the root',r'keep_under|::room$|advance_to'),('loop',r'run_batched')]
part=collections.Counter(); ins=collections.defaultdict(collections.Counter); lines=collections.Counter(); other=0
for i,(d,n,f) in enumerate(rows):
    own=n-kids[i]
    if own<=0: continue
    c=chain(i)
    if not any('run_batched' in x or 'iterate_batched' in x or 'advance_to' in x for x,_ in c): other+=own; continue
    p=next((k for x,_ in c for k,r in RULES if re.search(r,x)),'?'); part[p]+=own
    ins[p][c[0][0][-48:]]+=own
    ln=next((b for a,b in c if re.match(r'(pvsearch|pvnet|step|geom|map|state|lib|rules)\.rs',b)),''); lines[(p,ln)]+=own
t=sum(part.values()); print(t,'samples in the search,',other,'outside')
for p,v in part.most_common():
    print(f'{100*v/t:5.1f}% {p}: '+', '.join(f'{k} {100*w/t:.1f}' for k,w in ins[p].most_common(4)))
print('by line:')
for (p,l),v in lines.most_common(N): print(f'{100*v/t:5.1f}% {l}  [{p}]')
