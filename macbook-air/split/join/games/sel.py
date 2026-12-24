# sel.py RECORD OUT TABLE...: only the turns whose move costs something on the likely tiles (worked out in full in the table)
import json,sys
want={(r['game'],r['tick']) for f in sys.argv[3:] for r in (json.loads(x) for x in open(f) if x.endswith('\n')) if len(r['turns'])>1}
n=0
with open(sys.argv[2],'w') as o:
    for l in open(sys.argv[1]):
        if not l.endswith('\n'): continue
        v=json.loads(l)
        if (v['game'],v['tick']) in want: o.write(l); n+=1
print(n,'turns')
