# count.py FILE..: how often each side plays a turn that is worth less than another by its own count, and what that sums up to a game (of the first four by lines; `few`: only those with 5% of the lines or more)
import json,sys
G={};end=set()
for f in sys.argv[1:]:
    for l in open(f):
        if l.startswith('TURN '): d=json.loads(l[5:]); G.setdefault(d['game'],[]).append(d)
        elif l.startswith('GAME '): end.add(int(l.split()[1]))
G={g:t for g,t in G.items() if g in end}; n=sum(map(len,G.values()))
print(len(G),'games,',n,'moves')
for p in 'AB':
    s=[0]*6
    for T in G.values():
        for d in T:
            o=[t for t in d[p]['own']]; w=d[p]['worth']
            if w>8 or len(o)<2: continue
            gap=max(t[2] for t in o)-w; few=max([t[2] for t in o if t[1]>=.05]+[w])-w
            s[0]+=gap>.01; s[1]+=gap>.003; s[2]+=max(gap,0); s[3]+=few>.01; s[4]+=few; s[5]+=1
    print(f"{p}: worse by .01 in {100*s[0]/n:.1f}% of its moves, by .003 in {100*s[1]/n:.1f}%, sum {s[2]/len(G):.3f} a game; among turns with 5% of the lines: {100*s[3]/n:.1f}%, sum {s[4]/len(G):.3f} a game")
