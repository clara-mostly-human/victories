import sys; sys.path.insert(0,'/private/tmp/claude-502/s/621602841417/scratchpad')
import json,collections,math
S='/private/tmp/claude-502/s/621602841417/scratchpad/mt/'
T=[json.loads(l) for l in open(S+'turns.jsonl')]
def dist(t): return max(abs(t['us']['at'][i]-t['them']['at'][i]) for i in (0,1))
for name,sel in (('our dash ready',lambda t:t['us']['dash']==0),('our dash gone',lambda t:t['us']['dash']>0)):
    for what in ('all','steps only'):
        o=[0,0]; no=0; n=0; exp=[0,0]
        for t in T:
            if not sel(t): continue
            g=collections.defaultdict(list)
            for w in t['ways']:
                if w['kind']!='way' or w['net'][3] is None or (what!='all' and w['go'].startswith('dash')): continue
                g[json.dumps(w['attack'])].append(w)
            for v in g.values():
                if len(v)<2: continue
                for k in (0,1):
                    y=[w['net'][2+k] for w in v]; m=sum(y)/len(y); o[k]+=sum((a-m)**2 for a in y)
                no+=sum(w['spread']**2 for w in v)*(len(v)-1)/len(v)/8; n+=len(v)-1
        print(name,what,'variance between moves: 12 ticks %.1f, 24 ticks %.1f; of that by chance (spread^2/8) %.1f'%(o[0]/n,o[1]/n,no/n))
