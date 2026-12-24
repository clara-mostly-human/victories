# Every 2 minutes: download replays of shock-trooper losses to 2600+ bots and of every game against songbird
# (songbirdx_com / sonbirdx_com_easy) into the feed folder, for upload to the shared folder.
import sqlite3,time,os,urllib.request,json
out='/Volumes/Projects/infra/ha/out/replay-feed'; os.makedirs(out,exist_ok=True)
since=int(os.environ.get('SINCE_MS','0'))
seen=set(os.listdir(out))
while True:
    try:
        c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
        rows=c.execute("""select match_id,bot,opponent,result,opponent_rating from matches where ended_ms>=? and result is not null and
          ((bot='shock-trooper' and result='loss' and opponent_rating>2600) or lower(opponent) like '%songbird%' or lower(opponent) like '%sonbird%')""",(since,)).fetchall()
        c.close()
        for m,bot,opp,res,rating in rows:
            pre='loss' if (bot=='shock-trooper' and res=='loss' and (rating or 0)>2600 and 'bird' not in opp.lower()) else 'songbird'
            name=f'{pre}-{m}.jsonl.gz'
            if name in seen: continue
            try:
                urllib.request.urlretrieve(f'https://victrisarena.com/replays/{m}.jsonl.gz',os.path.join(out,name)); seen.add(name)
                with open(os.path.join(out,'index.tsv'),'a') as f: f.write(f'{name}\t{bot}\t{opp}\t{res}\t{rating}\n')
            except Exception as e: pass
    except Exception as e: pass
    time.sleep(120)
