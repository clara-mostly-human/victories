# python3 -I round.py FILE: when the solver spoke on hidden turns (GUIDE_ROUND=1)
import re,sys,collections
c=collections.Counter(); at=[]; zero=[]; n=0; ch=[]
for l in open(sys.argv[1]):
    m=re.match(r'ROUND tick (\d+) me (.*?): (\[.*\]) was (.*?) now (.*)',l)
    if not m: continue
    n+=1; g=eval(m[3].replace('Some(','(').replace('None','()'))
    c['guesses',len(g)]+=1
    d=[(x[4][-1][0] if x[4] else 0) for x in g]
    c['least',min(d)]+=1; c['first guess',d[0]]+=1; c['best of them',max(d)]+=1
    if d[0]==0: zero.append((m[1],m[2],[(x[0],x[1]) for x in g]))
    if any(s[2]>s[3] for x in g for s in x[4][-1:]): c['refused']+=1
    if m[4]!=m[5]: c['changed']+=1; ch.append((m[1],m[4],m[5]))
    if g[0][4]: at.append(g[0][4][0][1])
print(n,'turns'); [print(' ',k,v) for k,v in sorted(c.items(),key=str)]
at.sort(); print('first word on the likeliest guess, ms:',[at[int(len(at)*q)] for q in (.1,.25,.5,.75,.9)] if at else None)
print('no word at all on the likeliest:',zero[:12]); print(ch)
