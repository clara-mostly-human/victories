import sqlite3,os,json,gzip,urllib.request,time
O='/private/tmp/claude-501/s/780094771699/scratchpad/zonecount-replays/'
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
R=c.execute("SELECT match_id,bot,version,opponent,opponent_version,result,started_ms,lost_turns,reason,opponent_rating FROM matches WHERE map LIKE 'col%' AND voided=0 AND result IS NOT NULL AND started_ms>=1797897600000 AND bot IN('spy-master','shock-trooper','quarter-master','foot-soldier')").fetchall()
json.dump(R,open(O+'../zonegames.json','w')); n=0
for r in R:
    m=r[0]; p=O+m+'.jsonl'
    if os.path.exists(p): continue
    g=f'/Volumes/Projects/victris/data/corpus-remote/replays/{m[:5]}/{m}.jsonl.gz'
    try:
        b=open(g,'rb').read() if os.path.exists(g) else urllib.request.urlopen(urllib.request.Request(f'https://victrisarena.com/replays/{m}.jsonl.gz',headers={'User-Agent':'replay-collector/1.0'}),timeout=30).read()
        open(p,'wb').write(gzip.decompress(b)); n+=1
        if not os.path.exists(g): time.sleep(0.3)
    except Exception as e: print('missing',m,e)
print('games',len(R),'new',n,flush=True)
