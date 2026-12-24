# incl.py SAMPLE THREAD_TAIL [n]: inclusive share by function and line for one thread
import re,sys,collections
L=open(sys.argv[1]).read().split('\n'); tail=sys.argv[2]; n=int(sys.argv[3])
on=False; st=[]; inc=collections.Counter(); inl=collections.Counter(); tot=0
for l in L:
    if re.match(r'^\s+\d+ Thread_',l):
        on=('Thread_%s'%tail) in l or re.search(r'Thread_\d*%s\b'%tail,l) is not None
        if on: tot=int(l.split()[0])
        st=[]; continue
    if not on: continue
    m=re.match(r'^([\s+!:|]*)(\d+)\s+(.*?)\s+\(in',l)
    if not m: continue
    d=len(m.group(1)); k=int(m.group(2)); f=m.group(3)
    f=re.sub(r'^_RN\w*?(?=\d+(grow3|mill|marshal|victris))','',f)[:60]
    w=re.search(r'(\w+\.rs:\d+)$',l); w=w.group(1) if w else ''
    while st and st[-1][0]>=d: st.pop()
    if f not in [s[1] for s in st]: inc[f]+=k
    if (f,w) not in [(s[1],s[2]) for s in st]: inl[(f,w)]+=k
    st.append((d,f,w))
print('total',tot)
for f,k in inc.most_common(n): print(f'{100*k/tot:5.1f}% {f}')
print('--lines')
for (f,w),k in inl.most_common(n): print(f'{100*k/tot:5.1f}% {w:18s} {f[-48:]}')
