"""selfs.py SAMPLE BINARY: the search thread's own time by source line (from `sample` and the binary's line tables)"""
import re,sys,collections,subprocess
rows=[]
for l in open(sys.argv[1]):
    if 'Sort by top' in l or 'Total number in stack' in l: break
    m=re.match(r'^([ +!:|]*)(\d+) (.*)',l)
    if m: rows.append((len(m.group(1)),int(m.group(2)),m.group(3)))
kids=[0]*len(rows); st=[]
for i,(d,n,f) in enumerate(rows):
    while st and rows[st[-1]][0]>=d: st.pop()
    if st: kids[st[-1]]+=n
    st.append(i)
addr=collections.Counter(); other=collections.Counter()
for (d,n,f),k in zip(rows,kids):
    own=n-k
    if own<=0 or 'workq' in f or 'start_wqthread' in f: continue
    if 'bin-split' in f or 'in split' in f:
        # (sample gives several addresses when it lumped them: the first stands for all)
        a=re.search(r'\[(0x[0-9a-f]+)',f)
        if a: addr[a.group(1)]+=own; continue
    other[f.split('  ')[0][:60]]+=own
base=re.search(r'(0x[0-9a-f]+) - +0x[0-9a-f]+ \+?\S*split',open(sys.argv[1]).read()).group(1)
ks=list(addr); out=subprocess.run(['atos','-o',sys.argv[2],'-l',base,'-i']+ks,capture_output=True,text=True).stdout.strip().split('\n\n')
line=collections.Counter()
for k,o in zip(ks,out):
    fr=o.split('\n'); own=[x for x in fr if 'pvsearch.rs' in x or 'pvnet.rs' in x or 'step.rs' in x or 'lib.rs' in x or 'geom.rs' in x or 'map.rs' in x or 'state.rs' in x] or fr
    m=re.search(r'\(([^()]*:\d+)\)$',own[0]); line[m.group(1) if m else own[0][:80]]+=addr[k]
tot=sum(line.values())+sum(other.values()); print('samples',tot)
for k,v in (line+other).most_common(45): print(f'{100*v/tot:5.1f}% {k}')
