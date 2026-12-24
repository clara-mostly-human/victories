# since.py WEIGHED-GLOB: both forms' changes up to 10 ticks out of sight and later, hp saved at the true tile
import json,glob,sys,math
R=[json.loads(l) for f in sorted(glob.glob(sys.argv[1])) for l in open(f) if l.endswith('\n')]
def ms(l):
    if not l: return '-'
    m=sum(l)/len(l); return f'{len(l)}: {m:+.1f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.1f}, sum {sum(l):+.0f}, better {sum(v>.4 for v in l)} worse {sum(v<-.4 for v in l)}'
print(len({r['game'] for r in R}),'games',len(R),'turns; up to 10 ticks out of sight',sum(r['since']<=10 for r in R))
for al in (4,14):
    for name,ok in (('up to 10',lambda s:s<=10),('later',lambda s:s>10)):
        q=[(r,w) for r in R if ok(r['since']) for w in r['ways'] if w['alone']==al and w['changed']]
        print('alone',al,name,len(q),'changes |',' | '.join(f'{d} ticks {ms([r["gives"][d-1]-w["gives"][d-1] for r,w in q if len(w["gives"])>=d])}' for d in (4,5,6)))
