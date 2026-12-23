# likesplit.py NAME..: hp by whether the two saw each other when it was lost, by who has the power-up, a game (whole parts as played)
import json,sys,glob,os,collections,numpy as np
for n in sys.argv[1:]:
    H=collections.defaultdict(list); L=[json.loads(l) for l in open(f'end/{n}/hits.out')]
    see=collections.defaultdict(set); G=0
    for p in sorted(glob.glob(f'end/{n}/rep/*')):
        g=os.path.basename(p)[:-6]; h=json.loads(open(p).readline()); a=[b['name'] for b in h['bots']].index('A'); G+=1
        f=f"end/{n}/rec/columns-21-{h['seed']}-{a}.jsonl"
        if os.path.exists(f):
            for l in open(f):
                j=json.loads(l)
                if not j.get('hidden'): see[g].add(j['tick'])
        H[g]=a
    C=collections.Counter()
    for d in L:
        if 'hp' in d and 'tick' in d and d['g'] in H and d['tick']>=(400 if n[0] in 'gze' else 0):
            a=H[d['g']]; s='in sight' if any((d['tick']-k) in see[d['g']] for k in (0,1)) else 'hidden'; C[(s,'we lose' if d['v']==a else 'they lose',d['by'])]+=d['hp']
    print(n,G,'games'); 
    for s in ('in sight','hidden'):
        for b in ('shot','push','wall','frost','zone'): print('  %-9s %-6s we lose %5.1f, they %5.1f'%(s,b,C[(s,'we lose',b)]/G,C[(s,'they lose',b)]/G))
