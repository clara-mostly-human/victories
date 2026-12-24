import re,sys,collections
# self time by function, per thread; and inclusive in the main feeding thread
rows=[];th=None;T=collections.defaultdict(collections.Counter);I=collections.defaultdict(collections.Counter);path=[]
for l in open(sys.argv[1]):
    if l.startswith('Total number'): break
    m=re.match(r'^( +[+!|: ]*)(\d+) (\S+)(.*)$',l.rstrip())
    if not m: continue
    d=len(m.group(1)); n=int(m.group(2)); f=m.group(3); 
    if f.startswith('Thread_'): th=f; path=[]
    while path and path[-1][0]>=d: path.pop()
    src=re.search(r'(\w+\.(?:rs|c|m|metal):\d+)$',l.rstrip()); 
    if path: T[th][path[-1][1]]-=n
    T[th][f]+=n
    if f not in [p[1] for p in path]: I[th][f]+=n
    path.append((d,f))
def nm(f):
    f=re.sub(r'\bCs\w{10,13}_','',f); parts=re.findall(r'\d+([a-z_A-Z][a-zA-Z_0-9]*?)(?=\d|E|N|B|$|I|j|K|R|h)',f); return f[-70:] if not parts else f[:12]+'..'+f[-60:]
for t in I:
    tot=sum(v for v in T[t].values() if v>0)
    print('==',t,tot); 
    for f,n in I[t].most_common(int(sys.argv[2])): print('  incl',n,f[:140])
    for f,n in T[t].most_common(int(sys.argv[2])//2): print('  self',n,f[:140])
