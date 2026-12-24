# cpuans.py TICKS IN.jsonl OUT.jsonl CPU.jsonl...: answers of the CPU solver in the batch form (lo = hi = worth), in the order of IN; without those it has not
import json,sys
D=int(sys.argv[1]); W={}
for f in sys.argv[4:]:
    for l in open(f):
        try: d=json.loads(l)
        except Exception: continue
        for r in d['rows']:
            if r.get('d')==D and 'worth' in r: W[d['g']]=round(r['worth'],4)
n=no=0
with open(sys.argv[3],'w') as w:
    for l in open(sys.argv[2]):
        g=json.loads(l)['game']
        if g in W: w.write(json.dumps({'game':g,'d':D,'lo':W[g],'hi':W[g]})+'\n'); n+=1
        else: no+=1
print(n,'answers,',no,'without')
