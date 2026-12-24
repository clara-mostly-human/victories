"""parts.py SAMPLE BINARY: the searching (main) thread's time by part of the work, and by function inside each part."""
import re,sys,collections,subprocess
txt=open(sys.argv[1]).read(); name=sys.argv[2].split('/')[-1]
base=re.search(r'(0x[0-9a-f]+) - +0x[0-9a-f]+ \+?\S*'+re.escape(name),txt).group(1)
rows=[]; on=False
for l in txt.split('\n'):
    if 'Total number in stack' in l or 'Sort by top' in l: break
    m=re.match(r'^([ +!:|]*)(\d+) (.*)',l)
    if not m: continue
    d,n,f=len(m.group(1)),int(m.group(2)),m.group(3)
    if 'Thread_' in f: on='main-thread' in f or 'Main Thread' in f; 
    if on: rows.append((d,n,f))
kids=[0]*len(rows); up=[None]*len(rows); st=[]
for i,(d,n,f) in enumerate(rows):
    while st and rows[st[-1]][0]>=d: st.pop()
    if st: kids[st[-1]]+=n; up[i]=st[-1]
    st.append(i)
adr=lambda f:(re.search(r'\[(0x[0-9a-f]+)',f) or [None,None])[1] if 'in '+name in f else None
ks=sorted({adr(f) for _,_,f in rows if adr(f)})
sym={}
for i in range(0,len(ks),400):
    out=subprocess.run(['atos','-o',sys.argv[2],'-l',base,'-i']+ks[i:i+400],capture_output=True,text=True).stdout.strip().split('\n\n')
    for k,o in zip(ks[i:i+400],out): sym[k]=[x.split(' (in ')[0] for x in o.split('\n')]
def chain(i):
    c=[]
    while i is not None:
        f=rows[i][2]; a=adr(f); c+=sym[a] if a else [f.split('  ')[0]]; i=up[i]
    return c   # innermost first
RULES=[('hand-over to the GPU',r'gpunet_go|gpunet_state|GpuNet.*(go|done)'),('turn lists',r'lists_at|::lists\b|turns_full'),('inputs: working out',r'\bencode'),('inputs: into the batch',r'::put\b|GpuNet.*put'),
 ('game step',r'step_impl|Engine.*step|::step\b|state_at'),('walk down: choosing',r'select'),('stopped lines again',r'take_back|let_go'),('walk down: the rest',r'descend'),('results up the tree',r'report|::land\b'),('answers out of the batch',r'::take\b'),('filling batches',r'::play\b|::close\b|::send\b'),('tree cut and kept',r'::room\b|advance|start_from'),('loop and waiting',r'run_batched|iterate_batched')]
part=collections.Counter(); ins=collections.defaultdict(collections.Counter); other=collections.Counter(); mal=collections.Counter()
for i,(d,n,f) in enumerate(rows):
    own=n-kids[i]
    if own<=0: continue
    c=chain(i); s=' | '.join(c)
    if not re.search('run_batched|iterate_batched',s): other['outside the search']+=own; continue
    p=next((k for k,r in RULES if re.search(r,s)),'?'); part[p]+=own
    if re.search(r'malloc|free|xzm',c[0]): mal[p]+=own
    ins[p][c[0][:70]]+=own
t=sum(part.values()); print(t,'samples in the search;',dict(other))
for p,v in part.most_common():
    print(f'{100*v/t:5.1f}% {p}  (memory calls {100*mal[p]/t:.1f}%): '+', '.join(f'{k} {100*w/t:.1f}' for k,w in ins[p].most_common(int(sys.argv[3]) if len(sys.argv)>3 else 4)))
