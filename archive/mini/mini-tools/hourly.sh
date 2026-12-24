#!/bin/sh
S=/private/tmp/claude-501/s/780094771699/scratchpad; python3 -I $S/load.py 0.6; python3 -I - <<'PY'
import sqlite3,collections,time
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
print('last hour (bot, lost turns, games)',c.execute("select bot,sum(coalesce(lost_turns,0)),count(*) from matches where started_ms>? group by bot",((time.time()-3600)*1000,)).fetchall())
R=collections.defaultdict(collections.Counter)
for b,v,o,m,r in c.execute("select bot,version,opponent,map,result from matches where (bot,version) in (values ('quarter-master','v15'),('shock-trooper','v19'),('shock-trooper','v20'),('spy-master','v15'),('spy-master','v16'),('shock-trooper','v21'),('spy-master','v17'),('spy-master','v18'),('spy-master','v19'),('shock-trooper','v23'),('quarter-master','v13'),('quarter-master','v14'),('shock-trooper','v22')) and coalesce(voided,0)=0 and result is not null and not (bot='spy-master' and version='v16' and started_ms<1798037767000)"):
    R[b+' '+v,m,'songbirdx' if o=='songbirdx_com' else 'easy' if 'birdx' in o else 'others'][r]+=1
for k in sorted(R): print(k,dict(R[k]))
q="from matches where bot in('spy-master','shock-trooper','quarter-master') and started_ms>=1797959580000 and coalesce(voided,0)=0 and result is not null"
print(c.execute("select opponent,result,count(*) "+q+" and opponent like '%birdx_com%' group by 1,2").fetchall())
PY
curl -s "https://victrisarena.com/api/leaderboard" | python3 -I -c "
import json,sys
d=json.load(sys.stdin); L=d if isinstance(d,list) else d.get('leaderboard') or d.get('entries') or d.get('bots') or next(v for v in d.values() if isinstance(v,list))
print([(i,x.get('name') or x.get('bot') or x.get('bot_name'),x.get('rating')) for i,x in enumerate(L[:9],1)])"
python3 -I $S/scoutlines.py | grep "v15:\|v16:\|v20:\|v21:\|v17:\|v22:\|r v18:\|r v19:\|v23:\|master v1[2345]"; date -u +%T
