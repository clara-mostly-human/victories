# keep.py FILE MAP NEXT: FILE's whole pairs of games (both ended, no NaN in their turns) stay in it, all else goes to void/; prints the first pair that is still to be played
import sys,os,time
f,first=sys.argv[1],int(sys.argv[2]); L=open(f,errors='replace').read().splitlines(1)
G,cur={},[]
for l in L:
    cur.append(l)
    if l.startswith('GAME '): G[int(l.split()[1])]=cur; cur=[]
bad=lambda g: g not in G or any('"for_A":NaN' in l for l in G[g] if l.startswith('TURN '))
k=first; good=[]
while not bad(2*k) and not bad(2*k+1): good+=G[2*k]+G[2*k+1]; k+=1
rest=[l for g in sorted(G) if g>=2*k for l in G[g]]+cur
if any(l.startswith('TURN ') for l in rest): open('void/%s-%s'%(time.strftime('%H%M%S'),f),'w').writelines(rest)
open(f+'.new','w').writelines(good); os.replace(f+'.new',f); print(k)
