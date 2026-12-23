# place file -> jobs of the boiling down. args: PLACE TAG LEAST WINNING-A-JOB MAP
import sys,json,random
src,tag,least,per,M=sys.argv[1],sys.argv[2],float(sys.argv[3]),int(sys.argv[4]),sys.argv[5]
L=[json.loads(l) for l in open(src)]; random.seed(1); random.shuffle(L); i=n=0; cur=[]
def out():
    global i,n,cur
    if cur: open(f'qjobs/{tag}-{i:04d}.q','w').write(f'setup4 --map {M} --in IN --out OUT --max 3 --least {least-0.1} --slack 1000\n'+'\n'.join(json.dumps(v) for v in cur)+'\n'); i+=1
    cur=[]; n=0
for v in L:
    w=v.pop('win'); cur.append(v); n+=w
    if n>=per: out()
out(); print(i,'jobs')
