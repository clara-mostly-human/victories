#!/usr/bin/env python3
# holds the needs of known setups against other places: does the same shape win there too?
# IN: {"pl":[y,x,y,x],"c":[[me,them],..]} a line; OUT: {"pl":..,"ok":[[me,them,worth,ours],..],"asked":n} with those that hold and that no
# easier one there makes needless. Waits as in reduceq2.py.
import json,subprocess,os,sys
N,IN,OUT,HR,SOLVER,TMP,TH=int(sys.argv[1]),*sys.argv[2:7],float(sys.argv[7])
os.makedirs(TMP,exist_ok=True); asked=0
def short(x,y,q): return [x,y,100,2 if q[1] else 0,q[1]-1 if q[1] else 0]+list(q[2:])
def no_harder(a,b):
    (me,th),(m2,t2)=a,b
    return me[1]<=m2[1] and th[1]>=t2[1] and all(me[i]<=m2[i] and th[i]>=t2[i] for i in range(2,7)) and me[7]>=m2[7] and th[7]<=t2[7]
def solve(fs):
    p=f'{TMP}/s{os.getpid()}'
    open(p+'.sit','w').write(subprocess.run([HR,'--clean','--map',os.environ.get('MAP','columns-21')],input='\n'.join(json.dumps({'id':str(i),'f':f}) for i,f in enumerate(fs))+'\n',capture_output=True,text=True,check=True).stdout)
    if os.path.exists(p+'.out'): os.remove(p+'.out')
    subprocess.run([SOLVER,'--situations',p+'.sit','--max',str(N),'--bound','1','--no-shots','1','--out',p+'.out','--threads','1','--budget','60','--pairs','0','--one-bits','20','--near-bits','20','--entries','600000'],capture_output=True); import shutil; shutil.copy(p+'.sit','/Users/me/Projects/victris/race/setjobs/try/sit')
    r=[None]*len(fs)
    for l in open(p+'.out'):
        v=json.loads(l); x=[x for x in v['rows'] if 'worth' in x and x['d']==N]
        if x: r[int(v['g'])]=(x[0]['worth'],x[0]['ours'])
    return r
J=[json.loads(l) for l in open(IN)]
for v in J: v['ok']=[]; v['n']=0; v['no']=[]
while True:
    ask=[]
    for v in J:
        # what an easier one that holds covers is needless; what a harder one that fails rules out cannot hold
        c=[q for q in v['c'] if not any(no_harder(q,o[:2]) for o in v['ok']) and not any(no_harder(f,q) for f in v['no'])]
        top=[q for q in c if not any(p is not q and no_harder(q,p) and not no_harder(p,q) for p in c)]
        v['c']=[q for q in c if q not in top]
        for q in top: ask.append((v,q))
    if not ask: break
    for i in range(0,len(ask),400):
        part=ask[i:i+400]
        for (v,q),r in zip(part,solve([[short(v['pl'][1],v['pl'][0],q[0]),short(v['pl'][3],v['pl'][2],q[1])] for v,q in part])):
            v['n']+=1
            if r and r[0]>=TH: v['ok'].append(q+[round(r[0],3),r[1]])
            elif r: v['no'].append(q)
        for v,_ in part: pass
with open(OUT+'.part','w') as o:
    for v in J: o.write(json.dumps({'pl':v['pl'],'ok':v['ok'],'asked':v['n']})+'\n')
os.replace(OUT+'.part',OUT)
