import re,collections,sys
L=open(sys.argv[1]).read().split('\n')
T=[k for k,l in enumerate(L) if re.match(r'^\s+\d+ Thread_',l)]+[len(L)]
for a,b in zip(T,T[1:]):
    rows=[]
    for l in L[a:b]:
        m=re.match(r'^([\s+!:|]*)(\d+)\s+(.*?)\s+\(in',l)
        if m: rows.append((len(m.group(1)),int(m.group(2)),re.sub(r'^_RN\w*?(?=\d+(grow3|mill|marshal|victris))','',m.group(3))))
    if not rows or not any('desk' in r[2] or 'mill' in r[2] for r in rows): continue
    selfc=collections.Counter()
    for k,(d,n,f) in enumerate(rows):
        kids=0; d1=None
        for d2,n2,f2 in rows[k+1:]:
            if d2<=d: break
            if d1 is None: d1=d2
            if d2==d1: kids+=n2
        selfc[f]+=n-kids
    tot=rows[0][1]; print('==',L[a].strip()[:40],tot)
    for f,n in selfc.most_common(int(sys.argv[2])): print(f'{n:6d} {100*n/tot:5.1f}% {f[:100]}')
