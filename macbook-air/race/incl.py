import re,collections,sys
lines=open(sys.argv[1]).read().split('\n')
s=next(i for i,l in enumerate(lines) if 'Call graph' in l); e=next(i for i,l in enumerate(lines) if 'Total number in stack' in l)
rows=[]
for l in lines[s+1:e]:
    m=re.match(r'^([ +!:|]*)(\d+) (.*)$',l)
    if m: rows.append((len(m.group(1)),int(m.group(2)),re.sub(r'  \(in .*','',m.group(3))))
idle=re.compile(r'psynch|semwait|park|__ulock|mach_msg|kevent|workq_kernreturn|semaphore')
short=lambda f: next((n for n in('pure_two','one_tick','beats','value','gpu_pairs','pattern_without','reduce','lp_game','simplex','tables','table','step_impl','turns_full','swept','first_tiles','shot_tiles','malloc','free','memmove','write','keep','stored','ordered','turns','tables','finish','start','pool') if n in f),f[:50])
tot=0; path=collections.Counter(); stack=[]; n=len(rows)
for i,(d,c,f) in enumerate(rows):
    while stack and stack[-1][0]>=d: stack.pop()
    k=i+1; ch=0
    if k<n and rows[k][0]>d:
        cd=rows[k][0]
        while k<n and rows[k][0]>d:
            if rows[k][0]==cd: ch+=rows[k][1]
            k+=1
    sl=c-ch
    if sl>0 and not idle.search(f):
        tot+=sl
        st=[short(x[2]) for x in stack]+[short(f)]
        # key: caller chain of solver functions
        chain=[]
        for q in st:
            if q in('value','beats','pure_two','one_tick'): 
                if not chain or chain[-1]!=q: chain.append(q)
        top=st[-1]
        path[(' > '.join(chain[-3:]),top)]+=sl
    stack.append((d,c,f))
by=collections.Counter()
for (c,t),v in path.items(): by[c]+=v
for c,v in by.most_common(14):
    print(f"{100*v/tot:5.1f}% {c}")
    for (c2,t),w in path.most_common():
        if c2==c and w/tot>0.006: print(f"          {100*w/tot:5.1f}% {t}")
