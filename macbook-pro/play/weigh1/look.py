# look.py FILE..: what the turns of `play` with PLAY_TURNS=1 say about the two sides
import json,sys,re,collections,math
G={};end={}
for f in sys.argv[1:]:
    for l in open(f):
        if l.startswith('TURN '): d=json.loads(l[5:]); G.setdefault(d['game'],[]).append(d)
        elif l.startswith('GAME '): g=l.split(); end[int(g[1])]=(float(g[2]),int(g[3]),int(g[5]))
kind=lambda t: 'idle' if t=='idle' else '+'.join(sorted({'step' if 'step' in t else '', 'dash' if 'dash' in t else '', 'shot' if 'attack 0' in t else '','frost' if 'attack 1' in t else '','push' if 'attack: 2' in t or 'attack 2' in t else ''}-{''}))
K={p:collections.Counter() for p in 'AB'}; n=0
S={p:[0]*6 for p in 'AB'}; dis=[]
for g,T in G.items():
    if g not in end: continue
    for d in T:
        n+=1
        for p in 'AB':
            x=d[p]; K[p][kind(x['turn'])]+=1
            o=x['own']; best=max(o,key=lambda t:t[2]); q=S[p]
            q[0]+=x['part']; q[1]+=x['worth'] if x['worth']<9 else 0; q[2]+=best[2]-x['worth'] if x['worth']<9 else 0; q[3]+=x['for_A']; q[4]+=o[0][1]; q[5]+=best[2]-o[0][2]>.01
print(n,'moves in',len(end),'games')
for p in 'AB':
    print(p,'part of lines at its turn %.3f, worth %.4f, another of its first four worth more by %.4f, thinks for A %+.4f, first turn worth .01 less than another in %.1f%%'%(S[p][0]/n,S[p][1]/n,S[p][2]/n,S[p][3]/n,100*S[p][5]/n), dict((k,round(100*v/n,1)) for k,v in K[p].most_common(9)))
# hp taken: in which phase
for g in sorted(end):
    if g not in G: continue
    T=G[g]; at=lambda t: next((d for d in T if d['tick']>=t),T[-1])
    print(g,end[g],'hp A B at 100,200,300,400:',[tuple(at(t)['hp']) for t in (100,200,300,400) if t<end[g][2]],'A,B think for A at 200: %.3f %.3f'%(at(200)['A']['for_A'],at(200)['B']['for_A']))
