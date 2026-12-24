# python3 -I live.py FILE NAMES: hidden turns, each playbook against the first and the third against the second: value by the long search
# after the opponent's true turn (-1 to 1), over all turns looked at (0 where they play the same); and how sure each picture was
import json,math,sys
R=[json.loads(l) for l in open(sys.argv[1])]; N=sys.argv[2].split(',')
def ms(l): m=sum(l)/len(l); return m,1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l))
G=sorted({r['game'] for r in R}); print(len(R),'hidden turns of',len(G),'games')
pairs=[(0,i) for i in range(1,len(N))]+([(1,2)] if len(N)>2 else [])
for a,b in pairs:
    D=[]; k=0
    for r in R:
        A,B=r['books'][a],r['books'][b]
        if A['turn']==B['turn'] or A['worth'] is None: D.append(0.0); continue
        k+=1; D.append(B['worth']-A['worth'])
    m,s=ms(D); by=[sum(d for d,r in zip(D,R) if r['game']==g) for g in G]
    print(f'{N[b]} against {N[a]}: another turn on {k} of {len(R)}; value a turn {m*1000:+.2f} ± {s*1000:.2f} thousandths; a game {sum(by)/len(by):+.3f}, better in {sum(v>0 for v in by)} of {len(by)} games')
for i,n in enumerate(N):
    S=[r['sure'][i] for r in R if r['since']>0]; print(f"{n}: weight on the true tile {sum(s[0] for s in S)/len(S):.3f}, within two {sum(s[1] for s in S)/len(S):.3f}, {sum(s[2] for s in S)/len(S):.1f} guesses, {sum(r['books'][i]['lines'] for r in R)/len(R):.0f} lines")
S=[r['books'][-1]['solver'] for r in R if r['books'][-1]['solver']]; print('solver changed',sum(s[1] for s in S),'of',len(S))
