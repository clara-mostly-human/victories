import json,glob
W='/Users/me/Projects/victris/race/setjobs/'
def st(L):
    d={};s=0
    for l in L:
        v=json.loads(l); m=max([x['d'] for x in v['rows'] if 'worth' in x] or [0]); d[m]=d.get(m,0)+1; s+=sum(x.get('secs',0) for x in v['rows'])
    return sum(d.values()),sorted(d.items()),'%.1f s each'%(s/max(1,sum(d.values())))
print('kept',st([l for l in open(W+'in/frost-kept.jsonl') if l[0]=='{']))
print('here',st([l for f in glob.glob(W+'frost/*.part') for l in open(f) if l.endswith('\n')]))
