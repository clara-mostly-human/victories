import json,sys,subprocess,collections
rep,match,seat=sys.argv[1],sys.argv[2],int(sys.argv[3])   # seat 1 or 2
me=seat-1; op=1-me
why={}
for l in open('/Volumes/Projects/victris/logs/shock-trooper/shock-trooper-2026-12-22.jsonl'):
    if match in l and '"t":"tick"' in l:
        d=json.loads(l); why[d['tick']]=(d.get('why'),d.get('us',0)/1000,d.get('enemy_seen'))
out=subprocess.run(['/Volumes/Projects/victris/field-marshal/target/release/tickdump'],input=rep+'\n',capture_output=True,text=True).stdout.splitlines()
rows=[json.loads(x) for x in out]
lost=[];pads=collections.Counter();insight=0;outsight=0;bycause=collections.Counter()
for r in rows:
    if 't' not in r: continue
    t=r['t']
    for e in r['ev']:
        k=e['kind']; cause=None; dmg=0
        if k=='hit' and e['target']==seat: cause=e['attack']+(' (ricochet)' if e.get('ricochet') else ''); dmg=e['damage']
        elif k=='wall_slam' and e.get('target')==seat: cause='wall slam'; dmg=e['damage']
        elif k=='zone_damage' and e['fighter']==seat: cause='zone'; dmg=e['damage']
        elif k=='collision' and seat in e.get('fighters',[]): cause='collision'; dmg=e['damage']
        elif k=='pickup': pads[(('us' if e['fighter']==seat else 'them'),e['pickup'])]+=1
        if cause:
            prev=[why.get(x,(None,0,None))[0] for x in range(t-5,t+1)]
            lost.append((t,dmg,cause,r['saw'],prev,why.get(t,(None,0,None))[1]))
            bycause[cause]+=dmg
            if r['saw']: insight+=dmg
            else: outsight+=dmg
print(f"== {match}  shock-trooper fighter {seat}")
for t,d,c,s,p,u in lost:
    print(f"t{t:3d} -{d:2d} {c:20s} {'in sight ' if s else 'OUT sight'} why t-5..t: {' '.join(str(x) for x in p)}")
print('hp lost: in sight',insight,'out of sight',outsight,'by cause',dict(bycause))
print('pads',dict(pads))
w=collections.Counter(v[0] for v in why.values()); print('decisions',dict(w),'late/cut/lost:',{k:v for k,v in w.items() if k and ('cut' in k or 'late' in k or 'lost' in k)},'max think',max(v[1] for v in why.values()))
print('end',[r for r in rows if 'end' in r])
