# referee.py FILE..: where a side plays a turn that is worth .01 less than another by its own count (that one with 5% of the lines or more): what the OTHER side's search says of the two turns
import json,sys
G={};end={}
for f in sys.argv[1:]:
    for l in open(f):
        if l.startswith('TURN '): d=json.loads(l[5:]); G.setdefault(d['game'],[]).append(d)
        elif l.startswith('GAME '): g=l.split(); end[int(g[1])]=float(g[2])
for p,q in ('AB','BA'):
    n=both=agree=0; su=so=0.; parts=[]; ex=[]; newp=[]; top=0
    for g in end:
        for d in G[g]:
            x=d[p]
            if x['worth']>8: continue
            c=[t for t in x['own'] if t[1]>=.05]
            if not c: continue
            b=max(c,key=lambda t:t[2])
            if b[2]-x['worth']<=.01: continue
            n+=1; su+=b[2]-x['worth']; parts.append((x['part'],b[1])); newp.append(x['new_lines']/max(x['lines'],1))
            o={t[0]:t for t in d[q]['other']}
            if x['turn'] in o and b[0] in o:
                both+=1; agree+=o[b[0]][2]>o[x['turn']][2]; so+=o[b[0]][2]-o[x['turn']][2]; top+=d[q]['other'][0][0]==b[0]
            ex.append((b[2]-x['worth'],g,d['tick'],x['turn'],round(x['part'],2),b[0],round(b[1],2)))
    if not n: continue
    print(f"{p}: {n} such moves, {n/len(end):.1f} a game, on average {su/n:.3f} worse; it had {100*sum(a for a,_ in parts)/n:.0f}% of the lines at its turn and {100*sum(b for _,b in parts)/n:.0f}% at the better one; {100*sum(newp)/n:.0f}% of its lines were new")
    print(f"   {q} has both turns on its list in {both}: it too thinks the other one better in {agree}, on average by {so/max(both,1):+.4f}; that one is {q}'s first for {p} in {top}")
    for e in sorted(ex,reverse=True)[:6]: print('     ',e)
