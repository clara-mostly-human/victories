# lines.py FILE..: new lines of A and B by phase of the game, and in moves with a real choice (no turn has 95% of the lines of either side)
import json,sys,statistics as st
T=[]
end=set()
for f in sys.argv[1:]:
    g=[]
    for l in open(f):
        if l.startswith('TURN '): g.append(json.loads(l[5:]))
        elif l.startswith('GAME '): T+=g; g=[]; end.add(l.split()[1])
def say(name,S):
    if not S: return
    a=[d['A']['new_lines'] for d in S]; b=[d['B']['new_lines'] for d in S]
    print(f"{name:34s} {len(S):5d} moves; middle one: A {st.median(a):8.0f} B {st.median(b):8.0f}; A has fewer in {100*sum(x<y for x,y in zip(a,b))/len(S):4.1f}%, less than half in {100*sum(2*x<y for x,y in zip(a,b))/len(S):4.1f}%")
real=lambda d: max(d['A']['own'][0][1],d['B']['own'][0][1])<.95
say('all',T); say('with a real choice',[d for d in T if real(d)])
for lo,hi in ((0,100),(100,200),(200,300),(300,400),(400,450),(450,700)): say(f'ticks {lo}-{hi}, a real choice',[d for d in T if lo<=d['tick']<hi and real(d)])
for lo,hi in ((0,40),(40,80),(80,131)): say(f'the weaker has {lo}-{hi} hp, choice',[d for d in T if lo<=min(d['hp'])<hi and real(d)])
