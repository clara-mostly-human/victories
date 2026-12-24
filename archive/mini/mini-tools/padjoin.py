import gzip,json,collections,glob,time,os
D='/Volumes/Projects/victris/data'; LOG='/Volumes/Projects/victris/logs/spy-master/spy-master-2026-12-22.jsonl'
def rd(p): return [json.loads(l) for l in gzip.open(p,'rt')]
R={d['tick']:d for d in rd(D+'/corpus-remote/replays/g6315/g6315727_08869975.jsonl.gz') if d.get('type')=='tick'}
F=rd(D+'/fights/2026-12-22/g6315727_08869975-spy-master.jsonl.gz')
V={};I={};O={}
for d in F:
    if d['t']=='in' and d['msg']['type']=='observation': V[d['msg']['tick']]=d['msg']; I[d['msg']['tick']]=d['ts']
    if d['t']=='out' and d['msg'].get('tick') is not None: O[d['msg']['tick']]=(d['ts'],d['msg'])
cheb=lambda a,b:max(abs(a[0]-b[0]),abs(a[1]-b[1]))
print('start',time.strftime('%H:%M:%SZ',time.gmtime(F[0]['started_ms']/1000)))
rs=collections.Counter(r['turns']['1'].get('reason','played') for r in R.values() if '1' in r['turns']); print('all game: reasons',dict(rs),'ms>=1000',sum((r['turns'].get('1',{}).get('ms') or 0)>=1000 for r in R.values()))
print('timeout ticks',[t for t,r in R.items() if r['turns'].get('1',{}).get('reason')])
for t in list(range(255,263))+list(range(383,436)):
    v=V.get(t)
    if not v: print(t,'NO VIEW'); continue
    m=v['self']; e=v['enemies'][0] if v['enemies'] else None; r=R[t]['turns'].get('1',{})
    s={k:(x if k=='move' or not isinstance(x,dict) else x.get('name')) for k,x in O[t][1].items() if k!='tick'} if t in O else 'NOTHING SENT'
    h=[(p['pos'],p['ready_in'],cheb(p['pos'],m['pos'])) for p in v['pickups'] if p['kind']=='health']
    print(t,m['pos'],'hp',m['hp'],m['state'],'movecd',m['cooldowns']['move'],'slow',m['slow_ticks_left'],'zone',v['zone']['radius'],'en',(e['pos'],e['hp']) if e else None,'pads',h,'sent',s,'bot ms',O[t][0]-I[t] if t in O else None,'server',r.get('reason') or r.get('ms'))
print('\nclean games since 17:13Z')
tot=collections.Counter()
for l in open(LOG):
    if '"t":"match"' not in l: continue
    d=json.loads(l); g=d['match']
    st=d['ts']/1000-0
    f=glob.glob(D+'/corpus-remote/replays/*/'+g+'.jsonl.gz')
    if st<1797959580+60: continue
    c=d['charge_ms']; tm=None
    if f:
        L=rd(f[0]); me=[str(b['id']) for b in L[0]['bots'] if b['name']=='spy-master'][0]
        tm=sum(1 for x in L if x.get('type')=='tick' and x['turns'].get(me,{}).get('reason')=='timeout')
    tot['games']+=1; tot['ticks']+=d['final_tick']; tot['lost']+=c['lost_turns']; tot['refused']+=d['server_refusals']; tot['with replay']+=bool(f); tot['timeouts in replays']+=tm or 0; tot['p99>=1000']+=c['p99']>=1000; tot['capped']+=d.get('net_capped') or 0; tot[d['result']]+=1
    print(time.strftime('%H:%M',time.gmtime(st)),g,d['map'],d['opponent'],d['result'],'ticks',d['final_tick'],'lost',c['lost_turns'],'refused',d['server_refusals'],'p50',c['p50'],'p99',c['p99'],'capped',d.get('net_capped'),'replay timeouts',tm)
print(dict(tot))
