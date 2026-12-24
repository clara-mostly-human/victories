import sys; sys.path.insert(0,'/private/tmp/claude-502/s/621602841417/scratchpad')
import mv,json
from mv import *
def steps(T): 
    for t in T: t['ways']=[w for w in t['ways'] if not w['go'].startswith('dash')]
calm=lambda t: not t['state']['areas'] and not t['state']['projectiles']
print(sum(map(calm,T)),'calm of',len(T))
steps(T)
def cd(t,w,k): return t[w]['attacks']
K={}
base={'our dash ready':lambda t:t['us']['dash']==0,'our dash gone':lambda t:t['us']['dash']>0}
for a,f in base.items():
    for c,g in (('calm',calm),('something in the air',lambda t:not calm(t))):
        K[f'steps only, {a}, {c}']=lambda t,f=f,g=g:f(t) and g(t)
        for q,(lo,hi) in {'within 2':(1,2),'3-4':(3,4),'5+':(5,30)}.items():
            K[f'steps only, {a}, {c}, {q}']=lambda t,f=f,g=g,lo=lo,hi=hi:f(t) and g(t) and lo<=dist(t)<=hi
for kn,sel in K.items():
    print(kn)
    for k,tk in ((2,12),(3,24)):
        for n in names: print(f'   {tk:2d} {n:6s}',run(n,sel,k))
