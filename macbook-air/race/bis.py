import json,subprocess,random,os,sys
T=os.environ['TMPDIR']; b='/Users/me/Projects/victris/race/'
r=[json.loads(l) for l in open(b+'runs/pl_p100.jsonl')][:100]
key=lambda j:'%s %d seat%d'%(j['g'],j['t'],j['x'])
S=[key(j) for j in r]; bad='g5112578_65c2f2fd 32 seat0'
B=sys.argv[1]
def run(s,tag='z'):
    open(T+'/z.t','w').write('\n'.join(s)+'\n')
    o=subprocess.run([b+'bis.sh',B,T+'/z.t',tag],capture_output=True,text=True).stdout
    v=[json.loads(l) for l in o.splitlines()]; v=[j for j in v if j['d']==3]
    return v and (v[0]['lo'],v[0]['hi'])
print('all',run(S)); print('alone',run([bad]))
rest=[s for s in S if s!=bad]
wrong=lambda v: v and v[0]>-3.51
while len(rest)>1:
    h=len(rest)//2; a,c=rest[:h],rest[h:]
    x=run(a+[bad]); 
    if wrong(x): rest=a; print(len(rest),x); continue
    x=run(c+[bad])
    if wrong(x): rest=c; print(len(rest),x); continue
    print('neither half',len(rest)); break
print(rest[:6])
open(T+'/bad.t','w').write('\n'.join(rest+[bad])+'\n')
n=4
import time
t0=time.time()
while len(rest)>1 and time.time()-t0<45:
    c=max(1,len(rest)//n); hit=False
    for i in range(0,len(rest),c):
        q=rest[:i]+rest[i+c:]; x=run(q+[bad])
        if wrong(x): rest=q; hit=True; print(len(rest),x,flush=True); n=max(n-1,2); break
    if not hit:
        if c==1: break
        n=min(2*n,len(rest))
print(len(rest),rest[:8]); open(T+'/bad.t','w').write('\n'.join(rest+[bad])+'\n')
