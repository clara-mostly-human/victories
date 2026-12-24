import json,sys,collections
S=collections.defaultdict(lambda:[0,0,0,0]); 
f=sys.argv[1] if len(sys.argv)>1 else 'runs/cpu64.jsonl'
for l in open(f):
    j=json.loads(l)
    for r in j['rows']:
        s=S[r['d']]; ok=not r.get('stopped') and r.get('nodes') is not None
        if ok: s[0]+=1; s[1]+=r['secs'] or 0; s[2]+=r['steps'] or 0
        else: s[3]+=1
for d in sorted(S): print(d,'done',S[d][0],'secs %.3f'%S[d][1],'steps',S[d][2],'not',S[d][3])
