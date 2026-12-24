import json,sys,time,glob
want=int(sys.argv[1]); D='/Volumes/Projects/victris/logs/foot-soldier/foot-soldier-*.jsonl'
def games():
    g={}
    for f in sorted(glob.glob(D))[-2:]:
        for l in open(f,errors='ignore'):
            if '"t":"hello"' in l:
                d=json.loads(l)
                if d['version']=='v30': g.setdefault(d['match'],{})
            elif '"t":"match"' in l:
                d=json.loads(l)
                if d['match'] in g: g[d['match']]=d
    return {m:d for m,d in g.items() if d}
while len(games())<want: time.sleep(15)
for m,d in games().items():
    print(m,d['map'],d['opponent'],d['result'],'ticks',d['final_tick'],'think ms',{k:round(v/1000) for k,v in d['think_us'].items()},'sent',d['charge_ms'],'refused',d['server_refusals'],d['rejected_parts'],'fresh',round(d['fresh_avg']),'panics',d['panics'],'tracking',d['tracking'])
