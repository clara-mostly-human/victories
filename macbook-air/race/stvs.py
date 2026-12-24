# stvs.py NEW.jsonl TICKS OLD...: answers of a stream against others (the batch form, or a CPU file)
import json,sys
D=int(sys.argv[2]); near=0.01*(1+0.8*(D-2))+2e-4
A={}
for l in open(sys.argv[1]):
    j=json.loads(l)
    if j['d']==D: A[j['g']]=(j['lo'],j['hi'])
s=sum(h-l<=2*near for l,h in A.values()); print(len(A),'answers,',s,'settled')
for f in sys.argv[3:]:
    n=w=e=0; m=0
    for l in open(f):
        j=json.loads(l)
        if 'rows' in j:
            r=[r for r in j['rows'] if r.get('d')==D and 'worth' in r]
            if not r or j['g'] not in A: continue
            b=(r[0]['worth'],)*2; g=j['g']
        else:
            g=j['game']
            if j['d']!=D or g not in A: continue
            b=(j['lo'],j['hi'])
        a=A[g]; n+=1; bad=a[0]>b[1]+2e-3 or a[1]<b[0]-2e-3; w+=bad
        if bad: print('  WRONG',g,a,b)
    print(f,n,'compared,',w,'wrong')
