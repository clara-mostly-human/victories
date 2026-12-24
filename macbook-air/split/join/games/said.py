# python3 -I said.py FILE...: how far the solver got, how often it changed the search's favourite, and how often a move it was never asked about is played
import json,collections,sys
P=[json.loads(l) for f in sys.argv[1:] for l in open(f) if l.endswith('}\n') and l[0]=='{']
for i in (2,3):
    for near in (True,False):
        S=[p['books'][i]['solver'] for p in P if (p['since']==0)==near and p['books'][i].get('solver')]; n=len(S)
        if n: print('book',i,'in sight' if near else 'out of sight',n,'turns; ticks',{k:f'{v/n:.0%}' for k,v in sorted(collections.Counter(s[0] for s in S).items())},f'changed {sum(s[1] for s in S)}, answer {sum(s[2] for s in S)}, unasked {sum(s[3] for s in S)}')
