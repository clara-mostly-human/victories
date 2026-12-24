# waits for spy-master's next finished v10 match (or a rollback condition); prints it and shock-trooper's figures over the same span
import json,time,sys,subprocess
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
seen=set(open(sys.argv[1]).read().split()) if len(sys.argv)>1 else set()
def P(a,q): a=sorted(a); return a[min(len(a)-1,int(len(a)*q))] if a else 0
def lines(b): return open(L%(b,b)).read().splitlines()
while True:
    sp=lines('spy-master'); new=None
    for l in sp:
        if '"t":"match"' in l and '"version":"v10"' in l:
            e=json.loads(l)
            if e['match'] not in seen: new=e; break
    if new: break
    time.sleep(5)
m=new['match']; ticks=[json.loads(x) for x in sp if m in x and '"t":"tick"' in x]
t0=min(d['ts'] for d in ticks); t1=max(d['ts'] for d in ticks)
us=[d.get('us',0)/1000 for d in ticks]; f=[d.get('fresh') or 0 for d in ticks if (d.get('why') or '').startswith('pv')]
why={}
for d in ticks: why[d.get('why')]=why.get(d.get('why'),0)+1
guess=[d.get('us',0)/1000 for d in ticks if 'guess' in (d.get('why') or '')]
st=[json.loads(x) for x in lines('shock-trooper') if '"t":"tick"' in x]
st=[d for d in st if t0<=d['ts']<=t1]
sus=[d.get('us',0)/1000 for d in st]; sf=[d.get('fresh') or 0 for d in st if (d.get('why') or '').startswith('pv')]
stm=[json.loads(x) for x in lines('shock-trooper') if '"t":"match"' in x]
stlost=[(e['match'],e['charge_ms']['lost_turns']) for e in stm if e.get('ts',0)>=t0-1000]
over=sum(1 for u in us if u>500)
print('SPY',m,new['result'],new['opponent'],new['map'],'tick',new.get('final_tick'),'lost',new['charge_ms']['lost_turns'],'refusals',new.get('server_refusals'),
      'max %.0f'%max(us),'p99 %.0f'%P(us,.99),'over500',over,'pv med %dk p10 %dk'%(P(f,.5)//1000,P(f,.1)//1000),'guess max %.0f n %d'%(max(guess) if guess else 0,len(guess)),'why',why)
print('ST in span: ticks',len(st),'max %.0f'%(max(sus) if sus else 0),'p99 %.0f'%P(sus,.99),'pv med %dk'%(P(sf,.5)//1000),'matches ending since',stlost)
bad=new['charge_ms']['lost_turns']>0 or any(x[1]>0 for x in stlost)
if bad:
    r=subprocess.run(['/private/tmp/claude-501/s/780094771699/scratchpad/spy-back-v9.sh','lost turn in v10 match '+m],capture_output=True,text=True)
    print('ROLLBACK',(r.stdout+r.stderr).strip()[-200:])
open(sys.argv[1],'a').write(m+'\n')
