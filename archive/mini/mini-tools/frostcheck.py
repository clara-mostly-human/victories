# frost hits in the bots' messages against the counter's, for every replayed game that has messages
import json,glob,gzip,os,subprocess,collections
OUR=('spy-master','shock-trooper','quarter-master')
rec={}
for p in glob.glob('/Volumes/Projects/victris/data/fights/2026-12-2[23]/*.jsonl.gz'):
    b=os.path.basename(p); rec[b.split('-')[0]]=p
R=[f for f in sorted(glob.glob('zonecount-replays/*.jsonl')) if os.path.getsize(f)]
out=subprocess.run(['zonecount/target/release/frostcount']+R,capture_output=True,text=True).stdout
same=diff=0; T=collections.defaultdict(lambda:[0]*7)
for l in out.splitlines():
    d=json.loads(l)
    if 'error' in d or d['wrong']: continue
    m=os.path.basename(d['file'])[:-6]
    mp=json.loads(open(d['file']).readline())['map']
    for i in (0,1):
        n=d['bots'][i]; k=('ours' if n in OUR else n if 'birdx' in n else 'others',mp); c=T[k]; c[0]+=1
        for j,w in ((1,'seen'),(4,'blind')):
            for q,x in enumerate(('thrown','hit','damage')): c[j+q]+=d['s'][i][w][x]
    if m in rec:
        got=collections.Counter(); seen=set()
        for raw in gzip.open(rec[m],'rt'):
            if 'frostburst' not in raw or '"hit"' not in raw: continue
            def w(o):
                if isinstance(o,dict):
                    if o.get('kind')=='hit' and o.get('attack')=='frostburst': got[o['attacker']]+=o['damage']
                    for v in o.values(): w(v)
                elif isinstance(o,list): [w(v) for v in o]
            w(json.loads(raw))
        c=[d['s'][i]['seen']['damage']+d['s'][i]['blind']['damage'] for i in (0,1)]
        if [got[1],got[2]]==c: same+=1
        else:
            diff+=1; D=[c[0]-got[1],c[1]-got[2]]; X=globals().setdefault('X',collections.Counter())
            fin=[d['s'][i][w].get('last',0) for i in (0,1) for w in ('seen','blind')]; last=[fin[0]+fin[1],fin[2]+fin[3]]
            X['all of it on the last tick' if D==last else 'messages more' if min(D)<0 else 'counter more, not only last tick']+=1
            if D!=last: print('differs',m,d['bots'],'messages',dict(got),'counter',c,'last tick',last)
print('games compared',same+diff,'the same',same,'different',diff)
print(dict(globals().get('X',{})))
print('games | in sight thrown hit damage | blind thrown hit damage | hp a throw')
for k in sorted(T): c=T[k]; print(k,c, round((c[3]+c[6])/max(1,c[1]+c[4]),2))
