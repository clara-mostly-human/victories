# st.py RUN...: what a run came to, in short
import json,sys
for r in sys.argv[1:]:
    for l in open(f'runs/{r}.err'):
        if l.startswith('{"mill'):
            m=json.loads(l)['mill']; d=m['deep']
            print(r,'wall %.1f gpu %.2f feeder %.1f listers %.1f duos %d ones %d trips %d duo_trips %d rounds %d; led %s gpu %d MB'%(m['wall'],m['gpu_busy'],d['feeder_s'],d['listers_s'],m['duos'],m['ones'],m['trips'],m['duo_trips'],m['rounds'],m['led'],d['gpu_mb']))
        if l.startswith('{"trios'):
            t=json.loads(l)['trios']; print('  ',json.dumps({k:v for k,v in t.items() if v}))
