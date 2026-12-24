# openm.py TAG FILE D: which of FILE stay open, beside the CPU's worth and plays from the fill
import sys,json,re
t,f,D=sys.argv[1],sys.argv[2],int(sys.argv[3])
C={}
for l in open('seven/seven-air-1615.jsonl'):
    j=json.loads(l)
    for r in j['rows']:
        if r['d']==D: C[(j['g'],str(j['t']))]=(r.get('worth',0),r.get('steps'),r.get('secs'))
R=[json.loads(l) for l in open('runs/wv_%s.jsonl'%t)]; R=[r for r in R if r['d']==D]; P=[l.split() for l in open(f)][:len(R)]
off=0; op=[]
for i,(p,r) in enumerate(zip(P,R)):
    c=C.get((p[0],p[1]))
    if c and not r['lo']-0.02<=c[0]<=r['hi']+0.02: off+=1; print('NOT THE CPU',i+1,p,r['lo'],r['hi'],c)
    if r['hi']-r['lo']>0.008*(1+0.8*(D-2))+0.0001: op.append((i+1,p[0][:9],p[1],round(r['lo'],3),round(r['hi'],3),c))
print(len(R),'open',len(op),'not the CPU',off)
for o in op: print(o)
