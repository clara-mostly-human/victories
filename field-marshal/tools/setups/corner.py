# boxes -> the hardest position each stands for, as whole situations. args: boxes-list-file N-sample seed out
import sys,json,random,subprocess,glob,os
B=[]
for p in sorted(glob.glob(sys.argv[1])):
    for l in open(p):
        b=json.loads(l)
        if 'stat' not in b and b['w']>=11.9: B.append(b)
random.seed(int(sys.argv[3])); S=random.sample(B,min(int(sys.argv[2]),len(B)))
least=lambda v:3 if v>=3 else v
def short(x,y,q): return [x,y,100,2 if q[1] else 0,q[1]-1 if q[1] else 0]+list(q[2:])
with open(sys.argv[4]+'.short','w') as o:
    for i,b in enumerate(S):
        y,x,y2,x2=b['pl']; m=b['me']; t=b['th']; t=[t[0],t[1]]+[least(v) for v in t[2:7]]+[t[7]]
        o.write(json.dumps({'id':f'{i}','f':[short(x,y,m),short(x2,y2,t)]})+'\n')
json.dump(S,open(sys.argv[4]+'.boxes','w'))
r=subprocess.run([os.environ.get('HITREAD','hitread'),'--clean'],input=open(sys.argv[4]+'.short').read(),capture_output=True,text=True,check=True).stdout
open(sys.argv[4]+'.sit','w').write(r); print(len(B),len(S))
