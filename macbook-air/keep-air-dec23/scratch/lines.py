# lines.py SAMPLE [N]: self and inclusive samples by function and by source line, of the busiest feeding thread
import re,sys,collections
p=sys.argv[1]; N=int(sys.argv[2]) if len(sys.argv)>2 else 25
def nm(f):
    f=re.sub(r'\bCs\w{10,13}_','',f); q=re.findall(r'\d([a-z_][a-zA-Z_0-9]*?)(?=\d|E|N|B|$|I|j|K|R|h|_0)',f); return (q[-1] if q else f)[:40]
T={}
th=None
for l in open(p):
    if l.startswith('Total number'): break
    m=re.match(r'^( +[+!|: ]*)(\d+) (\S+)(.*)$',l.rstrip())
    if not m: continue
    d=len(m.group(1)); n=int(m.group(2)); f=m.group(3)
    if f.startswith('Thread_'): th=f; path=[]; T[th]=[collections.Counter(),collections.Counter(),collections.Counter(),False]
    if th is None: continue
    src=re.findall(r'(\w+\.(?:rs|c|m|metal):\d+)',l); s=(src[-1] if src else '')
    while path and path[-1][0]>=d: path.pop()
    k=nm(f)+' '+s
    if path: T[th][0][path[-1][2]]-=n
    T[th][0][k]+=n
    if k not in [q[2] for q in path]: T[th][1][k]+=n
    if '4mill3one' in f or '4mill4deep' in f: T[th][3]=True
    path.append((d,f,k))
for th,(a,b,c,ok) in T.items():
    if not ok: continue
    print('==',th); print('self'); [print('  ',v,k) for k,v in a.most_common(N)]; print('incl'); [print('  ',v,k) for k,v in b.most_common(2*N)]
