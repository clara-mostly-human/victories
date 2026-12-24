# python3 -I hall.py FILE...: what the first playbook gives up on hidden turns on the true position, by what decided the turn and by how long the other was unseen
import json,sys,collections
P=[json.loads(l) for f in sys.argv[1:] for l in open(f) if l[0]=='{']
P=[p for p in P if p['books'][0]['gives']]
g=lambda p:p['books'][0]['gives'][-1]
print(len(P),'hidden turns priced, of',len({p['game'] for p in P}),'games; deepest',collections.Counter(len(p['books'][0]['gives'])+2 for p in P))
def row(n,l):
    if l: print(f"  {n}: {len(l)} turns, {sum(map(g,l))/len(l):.2f} hp a turn, {sum(map(g,l)):.0f} together; 8 or more {sum(g(p)>=8 for p in l)}, 15 or more {sum(g(p)>=15 for p in l)}, which hold {sum(g(p) for p in l if g(p)>=15):.0f} hp")
row('all',P)
for n,_ in collections.Counter(p['books'][0]['note'] for p in P).most_common(): row(n,[p for p in P if p['books'][0]['note']==n])
for a,b in ((1,1),(2,3),(4,6),(7,10),(11,20),(21,999)): row(f'unseen for {a} to {b} ticks',[p for p in P if a<=p['since']<=b])
for p in sorted(P,key=g,reverse=True)[:12]: print('   ',p['game'],p['tick'],p['map'],'since',p['since'],'at',p['at'],'hp',p['hp'],p['books'][0]['note'],json.dumps(p['books'][0]['turn']).replace('"',''),p['books'][0]['gives'],'sent',json.dumps(p['sent']).replace('"',''))
