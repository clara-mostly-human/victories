import json,collections,sys
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
OUR=('spy-master','shock-trooper','quarter-master')
kind=lambda n:'ours (GPU)' if n in OUR[:2] else 'ours (small net)' if n==OUR[2] else 'songbirdx' if n=='songbirdx_com' else 'easy twin' if 'birdx' in n else 'others'
T=collections.defaultdict(lambda:[0]*9)
for l in open(S+'padtrace-all.jsonl'):
    d=json.loads(l)
    if 'rows' not in d or not set(OUR)&set(d['bots']): continue
    n=len(d['rows'])
    for i in (0,1):
        a,b=kind(d['bots'][i]),kind(d['bots'][1-i])
        on=set()
        for t,w,p in d['took']:
            if w==i: on|=set(range(t,min(n,t+50)))
        k=T[d['map'],a,b]; k[0]+=1; k[1]+=len(on); k[2]+=n-len(on)
        for t,w in d['fired']:
            if w==i: k[3 if t in on else 4]+=1
        for t,w,x in d['hits']:
            if w==i: k[5 if t in on else 6]+=1; k[7 if t in on else 8]+=x
        # sight
for k in sorted(T):
    v=T[k]
    if v[0]<5: continue
    f=lambda x,i:50*x/v[i] if v[i] else 0
    print('%-11s %-17s against %-17s games %3d | power: shots %.1f hits %.2f damage %.0f | without: shots %.1f hits %.2f damage %.0f | damage x%.2f'%(k+(v[0],f(v[3],1),f(v[5],1),f(v[7],1),f(v[4],2),f(v[6],2),f(v[8],2),f(v[7],1)/max(.01,f(v[8],2)))))
