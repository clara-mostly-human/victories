import json,sys
R='/private/tmp/claude-501/s/934884134963/scratchpad/race'
for n in sys.argv[1:]:
    t0=int(open(f'{R}/{n}.t0').read()); 
    try: t1=int(open(f'{R}/{n}.t1').read())
    except: import time; t1=int(time.time())
    pos=0; nodes=0; gpu=0; steps=0; stopped=0; keys=set()
    for l in open(f'{R}/{n}.jsonl'):
        try: j=json.loads(l)
        except: continue
        pos+=1; keys.add((j['g'],j['t']))
        for r in j['rows']:
            if 'd' in r:
                nodes+=r.get('nodes',0) or 0; gpu+=r.get('gpu',0) or 0; steps+=r.get('steps',0) or 0
                if r.get('stopped'): stopped+=1
    cpu=[float(x) for x in open(f'{R}/{n}.cpu')]
    m=(t1-t0)/60
    print(f"{n}: {pos} positions in {m:.1f} min = {pos/m:.1f}/min; value nodes {nodes/m/1e3:.1f}k/min; GPU pairs {gpu/1e6/(t1-t0):.1f}M/s; cores busy {sum(cpu)/len(cpu)/100:.2f}; stopped {stopped}")
