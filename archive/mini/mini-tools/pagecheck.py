import json,urllib.request,sys,sqlite3
port=sys.argv[1]; g=lambda p: urllib.request.urlopen(f'http://127.0.0.1:{port}{p}',timeout=10).read().decode()
d=json.loads(g('/state.json')); c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
for b in d['bots']:
    q=c.execute("SELECT SUM(result='win'),SUM(result='loss'),SUM(result NOT IN('win','loss')) FROM matches WHERE bot=? AND version=? AND result IS NOT NULL AND voided=0",(b['bot'],b['version'])).fetchone()
    print(b['bot'],b['version'],'page',(b.get('version_wins'),b.get('version_losses'),b.get('version_draws')),b.get('version_score_pct'),'db',q,'| 24h',b['wins'],b['losses'],b['draws'])
h=g('/'); import re; i=h.index('W&ndash;L&ndash;D'); print(h[i-20:i+120]); 
for m in re.findall(r'\?bot=([\w-]+)">\1</a></strong>.*?class="n">(\d+(?:&ndash;|–)\d+(?:&ndash;|–)\d+)</td><td class="n">(.*?)</td>',h): print(m)
