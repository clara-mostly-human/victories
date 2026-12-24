# lastticks.py MATCH [N]: foot-soldier's last ticks: what the Air played, what the mini's own search would have played
import json,gzip,glob,sys
m=sys.argv[1]; n=int(sys.argv[2]) if len(sys.argv)>2 else 8; mini={}; out={}; obs={}
for f in sorted(glob.glob('/Volumes/Projects/victris/logs/foot-soldier/foot-soldier-*.jsonl'))[-2:]:
    for l in open(f):
        if m in l and '"t":"tick"' in l: d=json.loads(l); mini[d['tick']]=d
for l in gzip.open(glob.glob(f'/Volumes/Projects/victris/data/fights/*/{m}-foot-soldier.jsonl.gz')[0],'rt'):
    d=json.loads(l)
    if d['t']=='out' and 'tick' in d.get('msg',{}): out[d['msg']['tick']]=d['msg']
    if d['t']=='in' and d['msg'].get('type')=='observation': obs[d['msg']['tick']]=d['msg']
for t in sorted(obs)[-n:]:
    o=obs[t]; s=o['self']; a={k:v for k,v in out.get(t,{}).items() if k!='tick'}; k=mini.get(t,{}); b={x:y for x,y in k.get('turn',{}).items() if x!='tick'}
    print(t,'me',s['pos'],s['hp'],s['state'],s['buffs'],'cd',{k[:3]:v for k,v in s['cooldowns'].items() if v and k!='shout'},'they',[(x['pos'],x['hp'],x.get('dash_cooldown'),x['state']) for x in o['enemies']],'shots',[(p['pos'],p['owner'],p['damage'],p['attack']) for p in o['projectiles']],'\n   AIR',json.dumps(a),'| MINI',json.dumps(b),k.get('score'),[ {k:v for k,v in e.items() if k in('kind','attack','damage','attacker','fighter')} for e in o.get('events',[]) if e['kind'] in('hit','wall_slam','stunned','attack')])
