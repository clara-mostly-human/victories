# draws lines of a file and a position each that it matches, solves them: does the gain hold? args: FILE N MAP
import json,random,subprocess,sys,os
F,n,M=sys.argv[1],int(sys.argv[2]),sys.argv[3]; random.seed(int(sys.argv[4]) if len(sys.argv)>4 else 1)
L=open(F).read().splitlines(); S=[json.loads(l) for l in random.sample(L,n)]; J=[]
R=random.randint
for i,r in enumerate(S):
    mb=r.get('me_blocked',0); tb=r.get('them_blocked',0)
    hi=lambda v,top:top if v is None else min(v,top); lo=lambda v:v or 0
    def side(p,step,dash,g,ps,fr,blocked,pw): return [p[0],p[1],100,2 if blocked else 0,blocked-1 if blocked else 0,step,dash,g,ps,fr,pw]
    need=r['needs']; th=r['theirs']
    mbk=R(0,mb) if mb else 0
    ms=R(0,min(r['me_step'][1],1)); md=R(0,r['me_dash'][1] if mbk else min(10,r['me_dash'][1]))
    ts=R(min(r['them_step'][0],1),1) if r['them_step'][0]<=1 else r['them_step'][0]
    td=R(r['them_dash'][0],11); 
    if tb: tbk=R(tb,tb+2)
    else: tbk=1 if td==11 else 0
    if r['them_dash'][0]==11: tbk=1
    a=side(r['me'],ms,md,R(0,hi(need['gun'],5)),R(0,hi(need['push'],11)),R(0,hi(need['frost'],13)),mbk,R(r.get('power_least',1),60) if need['power'] else random.choice([0,0,R(1,60)]))
    b=side(r['them'],ts,td,R(lo(th['gun']),6),R(lo(th['push']),12),R(lo(th['frost']),14),tbk,0 if r.get('them_no_power') else random.choice([0,60,R(1,60)]))
    J.append({'id':str(i),'f':[a,b]})
p=f'/tmp/draw{os.getpid()}'; open(p+'.sit','w').write(subprocess.run([os.environ.get('HITREAD','hitread'),'--clean','--map',M],input='\n'.join(map(json.dumps,J))+'\n',capture_output=True,text=True,check=True).stdout)
subprocess.run([os.environ.get('GROW3','./grow3'),'--situations',p+'.sit','--max','3','--bound','1','--no-shots','1','--out',p+'.out','--threads','1','--budget','30','--pairs','0','--one-bits','20','--near-bits','20','--entries','600000'],capture_output=True)
k=bad=0
for l in open(p+'.out'):
    v=json.loads(l); w=[x['worth'] for x in v['rows'] if x.get('d')==3 and 'worth' in x]
    if not w: continue
    k+=1; r=S[int(v['g'])]
    if w[0]<r['gain']-.05: bad+=1; print('FAILS',r['id'],r['gain'],w[0],J[int(v['g'])]['f'])
print(k,'drawn,',bad,'fail')
