cd /Users/me/Projects/victris/race; for i in "$@"; do python3 -c "
import json,sys
for l in open('runs/$i.jsonl'):
    j=json.loads(l); print('$i',j['g'][:8],j['t'],[(r['d'],r['worth'],round(r['secs'],1)) for r in j['rows'] if 'd' in r])" 2>/dev/null; python3 grp.py $i 2>/dev/null; grep -o '"capped":[^]]*\]\|"taken_back":[0-9]*' runs/$i.err | tr '\n' ' '; tail -1 runs/$i.err | cut -c1-200; done
