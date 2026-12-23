import json,collections
def load(p='ticks.jsonl'):
    T={};H=collections.defaultdict(list);E={}
    for l in open(p):
        v=json.loads(l)
        if 'end' in v: E[v['g']]=v
        elif 'hit' in v: H[v['g']].append(v)
        else: T[(v['g'],v['t'])]=v
    return T,H,E
def sb(e): return [i for i in (0,1) if e['bots'][i]=='songbirdx_com'][0]
