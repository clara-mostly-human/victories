# gap.py N...: turns the rule would change with no limit of time (3 tiles, 1.5 hp, over 5 ticks), beside what it does in a move's time
import json,sys,glob
def load(p,ns): return {(r['game'],r['tick']):r for n in ns for f in glob.glob(p%n) for r in map(json.loads,open(f))}
ns=sys.argv[1:]; T=load('hrt-%s.t?',ns); W=load('hrw-%s.w?',ns)
def exp(r,i,d,n=3): 
    w=r['weights'][:n]; return sum(a*c[i][d-3] for a,c in zip(w,r['costs']))/sum(w)
def pick(r,f,lim=1.5):
    c=[f(i) for i in range(len(r['turns']))]; b=min(c); return max((i for i in range(len(c)) if c[i]<b+lim-1e-6),key=lambda i:r['turns'][i][1])
n5=n4=n45=0
for k,r in sorted(T.items()):
    if len(r['turns'])<2 or len(r['costs'][0])<len(r['turns']): continue
    p5=pick(r,lambda i:exp(r,i,5)); p4=pick(r,lambda i:exp(r,i,4)); p45=pick(r,lambda i:min(exp(r,i,4),exp(r,i,5)))
    n5+=p5!=0; n4+=p4!=0; n45+=p45!=0
    if (p5 or p4) and k in W:
        w=W[k]['ways'][0]
        print(k[0][:8],'tick',k[1],'since',r['since'],'searched',r['searched'],'| own move over 3 4 5 ticks',[round(exp(r,0,d),1) for d in(3,4,5)],'left at 4/5/both',p4,p5,p45,'share own',round(r['turns'][0][1],2),'| in time: depth',w['depth'],'refused',w['refused'],'changed',w['changed'],'first',w['first'] and round(w['first']),'| true tile saves',round(r['true'][0][2]-r['true'][p5][2],1))
print('changes with no limit: over 5 ticks',n5,'over 4',n4,'only where both say so',n45,'of',len(T))
