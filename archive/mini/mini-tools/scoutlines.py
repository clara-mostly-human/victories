# the hourly lines: each scout's playing version, counted from the fleet's database
import sqlite3
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True); T=1797959580000
S="opponent IN('songbirdx_com','sonbirdx_com_easy')"
def line(b,v,since,name):  # nothing printed for a version without games
    r=c.execute(f"SELECT COUNT(*),SUM(result='win'),SUM(result='loss'),SUM(result='draw'),SUM({S} AND result='win'),SUM({S} AND result='loss'),SUM(opponent='songbirdx_com' AND result='win'),SUM(opponent='songbirdx_com' AND result='loss'),SUM(COALESCE(lost_turns,0)) FROM matches WHERE bot=? AND version=? AND result IS NOT NULL AND voided=0 AND started_ms>=?",(b,v,since)).fetchone()
    if r[0]: print(f"{name}: games {r[0]} W-L-D {r[1]}-{r[2]}-{r[3]} songbirds {r[4]}-{r[5]} (songbirdx_com {r[6]}-{r[7]}) lost turns {r[8]}")
line('spy-master','v11',T,'spy-master v11 clean'); line('spy-master','v12',T,'spy-master v12 clean'); line('spy-master','v13',T,'spy-master v13'); line('spy-master','v14',T,'spy-master v14'); line('spy-master','v15',T,'spy-master v15'); line('spy-master','v16',1798037767000,'spy-master v16'); line('shock-trooper','v21',T,'shock-trooper v21'); line('shock-trooper','v22',T,'shock-trooper v22'); line('spy-master','v17',T,'spy-master v17'); line('shock-trooper','v20',T,'shock-trooper v20'); line('shock-trooper','v13',T,'shock-trooper v13 clean'); line('shock-trooper','v14',T,'shock-trooper v14 clean'); line('shock-trooper','v15',T,'shock-trooper v15 clean'); line('shock-trooper','v16',T,'shock-trooper v16'); line('shock-trooper','v17',T,'shock-trooper v17'); line('shock-trooper','v18',T,'shock-trooper v18'); line('shock-trooper','v19',T,'shock-trooper v19'); line('quarter-master','v11',T,'quarter-master v11 clean')
line('quarter-master','v12',T,'quarter-master v12 clean'); line('quarter-master','v13',T,'quarter-master v13'); line('quarter-master','v15',T,'quarter-master v15'); line('spy-master','v18',T,'spy-master v18'); line('spy-master','v19',T,'spy-master v19'); line('shock-trooper','v23',T,'shock-trooper v23')
t=c.execute("SELECT MIN(started_ms) FROM matches WHERE bot='quarter-master' AND version='v11'").fetchone()[0]
line('foot-soldier','v29',t,'foot-soldier since quarter-master v11 began'); line('field-marshal','v10',T,'field-marshal v10 clean'); line('foot-soldier','v29',T,'foot-soldier v29 clean')
print(c.execute("SELECT bot,version,rating,rank FROM ladder_versions WHERE rank IS NOT NULL").fetchall())

# the columns comparison, from the bots' own logs
import json,glob
for b,ver in (('shock-trooper','v14'),('shock-trooper','v15'),('shock-trooper','v16'),('shock-trooper','v17'),('shock-trooper','v18'),('shock-trooper','v19'),('shock-trooper','v20'),('spy-master','v12'),('spy-master','v13'),('spy-master','v14'),('spy-master','v15'),('spy-master','v16'),('shock-trooper','v21')):
    r={}; v=o=None
    for f in sorted(glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-2[2-9].jsonl')):
        for l in open(f):
            if '"t":"hello"' in l: d=json.loads(l); v=d['version']; o=d['opponent']
            elif '"t":"match"' in l and v==ver:
                d=json.loads(l)
                if d['map']=='columns-21' and not d.get('voided'):
                    k='songbirds' if 'bird' in o else 'others'; r.setdefault(k,{'win':0,'loss':0,'draw':0})[d['result']]+=1
    print('columns',b,ver,r)
