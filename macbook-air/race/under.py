import re,sys,collections
# under.py PROFILE NAME: who calls functions whose name holds NAME, inclusive
L=open(sys.argv[1]).read().split('\n'); want=sys.argv[2]; st=[]; C=collections.Counter()
for l in L:
    m=re.match(r'^([ +!:|]*)(\d+) (.*)$',l)
    if not m: continue
    d,c,f=len(m.group(1)),int(m.group(2)),re.sub(r'\s+\(in.*','',m.group(3))
    while st and st[-1][0]>=d: st.pop()
    if want in f and not any(want in s[1] for s in st):
        C[' < '.join(s[1][-34:] for s in reversed(st[-2:]))]+=c
    st.append((d,f))
for k,v in C.most_common(8): print(v,k)
