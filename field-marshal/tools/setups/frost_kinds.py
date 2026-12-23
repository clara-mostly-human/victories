# one real turn for each kind of frost turn (placement, how the other stands, both steps), most frequent first, as it is (F) and with our frost not ready (N). args: MAP LETTER TURNS-A-JOB
import json,collections,random,subprocess,sys,os
M,T,per=sys.argv[1],sys.argv[2],int(sys.argv[3]); random.seed(9); L=collections.defaultdict(list)
def mir(a,b): return min(((a[1] if not j else 20-a[1]),(a[0] if not i else 20-a[0]),(b[1] if not j else 20-b[1]),(b[0] if not i else 20-b[0])) for i in (0,1) for j in (0,1))
for p in ('new','new2','new3','new4'):
    for l in open(f'ticks-{p}-{M}.jsonl'):
        v=json.loads(l)
        if not v.get('saw'): continue
        for s in (0,1):
            a,b=v['f'][s],v['f'][1-s]
            if a[3]==0 and a[9]==0 and max(abs(a[0]-b[0]),abs(a[1]-b[1]))<=7 and (b[3]>0 or b[6]>=7) and not a[10] and not b[10]:
                L[mir(a,b)+(min(b[3],2),b[4],min(b[5],1),min(a[5],1))].append((f"{v['g']}.{v['t']}.{s}",a,b))
K=sorted(L,key=lambda k:(-len(L[k]),k)); o=[]; R=[]
for i,k in enumerate(K):
    g,a,b=random.choice(L[k]); a=list(a); b=list(b); a[2]=b[2]=100; n=list(a); n[9]=14
    R.append({'id':g,'key':k,'n':len(L[k]),'f':[a,b]}); o+= [json.dumps({'id':g+'F','f':[a,b]}),json.dumps({'id':g+'N','f':[n,b]})]
open(f'fr/fr9{T}.kinds','w').write('\n'.join(map(json.dumps,R))+'\n')
S=subprocess.run([os.environ.get('HITREAD','hitread'),'--clean','--map',M],input='\n'.join(o)+'\n',capture_output=True,text=True,check=True).stdout.splitlines(); assert len(S)==len(o)
h=open('qjobs/a--00setfr7c-0000.q').readline()
for j in range(0,len(S),2*per): open(f'qjobs/a--00setfr9{T}-{j//(2*per):04d}.q','w').write(h+'\n'.join(S[j:j+2*per])+'\n')
print(M,len(K),'kinds,',j//(2*per)+1,'jobs')
