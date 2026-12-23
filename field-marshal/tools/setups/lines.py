# plays every setup out from the hardest position it stands for, both at their best: where do the two stand after its 3 ticks?
# args: IN (a line {"pl","me","th","ours","theirs",..}) OUT TMP
import sys,json,subprocess,os
IN,OUT,TMP=sys.argv[1:4]; HR=os.environ.get('HITREAD','hitread'); SOLVER=os.environ.get('GROW3','./grow3'); N=3
least=lambda v:3 if v>=3 else v
def short(x,y,q): return [x,y,100,2 if q[1] else 0,q[1]-1 if q[1] else 0]+list(q[2:])
B=[json.loads(l) for l in open(IN)]; J=[]
for i,b in enumerate(B):
    y,x,y2,x2=b['pl']; m=b['me']; t=b['th']; t=[t[0],t[1]]+[least(v) for v in t[2:7]]+[t[7]]
    J.append({'id':str(i),'f':[short(x,y,m),short(x2,y2,t)],'line':[]})
best=lambda q:max(q,key=lambda u:u[1])[0]
mv=[(best(b['ours']),best(b['theirs'])) for b in B]; w=[None]*len(B)
for k in range(N):
    for j,m in zip(J,mv):
        if m: j['line'].append(m)
    r=subprocess.run([HR,'--clean'],input='\n'.join(map(json.dumps,J))+'\n',capture_output=True,text=True,check=True).stdout
    if k==N-1: break
    open(TMP+'.sit','w').write(r)
    if os.path.exists(TMP+'.out'): os.remove(TMP+'.out')
    subprocess.run([SOLVER,'--situations',TMP+'.sit','--max',str(N-1-k),'--bound','1','--out',TMP+'.out','--threads','1','--budget','60','--pairs','0','--one-bits','20','--near-bits','20','--entries','600000'],capture_output=True)
    mv=[None]*len(B)
    for l in open(TMP+'.out'):
        v=json.loads(l); x=[x for x in v['rows'] if x.get('d')==N-1-k and 'worth' in x]
        if x: mv[int(v['g'])]=(best(x[0]['ours']),best(x[0]['theirs']))
with open(OUT,'w') as o:
    for b,j,l in zip(B,J,r.splitlines()):
        v=json.loads(l); o.write(json.dumps({'pl':b['pl'],'me':b['me'],'th':b['th'],'w':b['w'],'line':j['line'],'f':v['f'],'full':len(j['line'])==N})+'\n')
