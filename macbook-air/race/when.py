# when.py TAG... : of runs of all.sh / fix.sh: when so many of all positions were solved, by depth (waves, ms on the GPU, ms in all)
import re,sys,ast
for T in sys.argv[1:]:
    R={}
    for l in open('/Users/me/Projects/victris/race/runs/fx_%s.err'%T,errors='replace'):
        m=re.match(r'(\d+) ticks: Went',l)
        if m: R.setdefault(int(m[1]),[]).append(ast.literal_eval(re.search(r'when: (\[.*\])',l)[1]))
    for d in sorted(R):
        w=R[d][0]; o=[]
        if d<4: continue
        for n in ((20,30,40,50,55) if w and w[-1][0]>=40 else (10,20,25,30,35)):
            x=[v for v in w if v[0]>=n]
            o.append('%d: %s'%(n,'%d w %d/%d ms'%tuple(x[0][1:]) if x else '-'))
        print(T,d,'ticks |',' | '.join(o),'| last',w[-1] if w else None)
