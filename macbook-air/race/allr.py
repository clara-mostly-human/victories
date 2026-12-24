import json,sys
for t in sys.argv[1:]:
    try: print(t,[ (round(j['lo'],3),round(j['hi'],3)) for j in map(json.loads,open('/Users/me/Projects/victris/race/runs/wv_%s.jsonl'%t))])
    except FileNotFoundError: print(t,'none')
