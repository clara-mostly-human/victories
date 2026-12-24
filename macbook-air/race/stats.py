import json,sys
for run in sys.argv[1:]:
    ls=[json.loads(l) for l in open(f'runs/{run}.jsonl')]
    n4=[max([r['d'] for r in j['rows'] if 'worth' in r],default=0) for j in ls]
    for l in open(f'runs/{run}.err'):
        if l.startswith('{"mill"'):
            r=json.loads(l)['mill']
            print(run,len(ls),'positions',{d:n4.count(d) for d in sorted(set(n4))},{k:(round(r[k],1) if isinstance(r[k],float) else r[k]) for k in ('wall','lines_ms','wait_ms','duos','duos_hard','lines','cells','played','ones','rounds','trips','duo_trips','led','led_cells','lists','ones_lists','forgot')},{k:r['deep'][k] for k in ('held_mb','gpu_mb','dropped','wants','kids','put_in')})
