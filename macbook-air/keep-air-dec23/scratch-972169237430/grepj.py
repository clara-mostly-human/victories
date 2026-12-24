import json,sys,re
pat=re.compile(sys.argv[2]); n=0
for l in open(sys.argv[1],errors='replace'):
    if not pat.search(l): continue
    try: d=json.loads(l)
    except Exception: continue
    ts=d.get('timestamp','')[5:16]; c=d.get('message',{}).get('content','')
    parts=[c] if isinstance(c,str) else [json.dumps(b.get('input') or b.get('content') or b.get('text') or '') for b in c]
    for p in parts:
        for m in pat.finditer(p):
            print(ts,d.get('type'),p[max(0,m.start()-130):m.end()+130].replace('\n',' ')); n+=1; break
    if n>45: break
