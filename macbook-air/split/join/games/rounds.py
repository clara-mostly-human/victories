# python3 -I rounds.py FILE...: GUIDE_ROUND=1's lines: on how many turns with a hidden opponent the solver had an answer, how deep, and when
import re,sys,collections,statistics as st
deep,least,first=collections.Counter(),collections.Counter(),[]; n=late=0
for f in sys.argv[1:]:
    for l in open(f):
        if not l.startswith('ROUND'): continue
        g=re.findall(r'\(\[(\d+), (\d+)\], ([\d.]+), (\d+), (None|Some\(\[[^\]]*\]\)), \[([^\]]*)\]\)',l)
        w=[[(int(a),float(b)) for a,b in re.findall(r'\((\d+), ([\d.]+),',x[5])] for x in g if int(x[3])>0]
        if not w: continue
        n+=1; ends=[a[-1][0] if a else 0 for a in w]
        deep[max(ends)]+=1; least[min(ends)]+=1
        t=[a[0][1] for a in w if a]
        if t: first.append(min(t))
        if ends[-1]==0 and max(ends)>0:
            late+=1
print(n,'turns; deepest answer by ticks',sorted(deep.items()),'; least over the guesses',sorted(least.items()),'; only the last guess(es) unanswered on',late)
if first: q=sorted(first); print('first answer after ms: half by',st.median(q),', nine of ten by',q[int(.9*len(q))])
