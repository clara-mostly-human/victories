# python3 -I grade2.py FILE: the turns a form changed against v11's own choice there: exact hp saved over 4, 5, 6 ticks and the long search's value
import json,math,sys
R=[json.loads(l) for l in open(sys.argv[1])]
def ms(l,k=1): m=sum(l)/len(l); return f'{m:+.{k}f} ± {1.96*math.sqrt(sum((v-m)**2 for v in l)/max(1,len(l)-1)/len(l)):.{k}f}'
def g(r,n):
    b=[u for u in r['by'] if u['ticks']==n]; return b[0]['gives_up'] if b else None
def line(name,S):
    if len(S)<2: print(name,len(S)); return
    out=[f'{name}: {len(S)}']
    for n in (4,5,6):
        x=[g(r,n)[0]-g(r,n)[1] for r in S if g(r,n)]
        if len(x)>1: out.append(f'{n} ticks {ms(x)} hp ({sum(v>.5 for v in x)} better, {sum(v<-.5 for v in x)} worse of {len(x)})')
    out.append('value '+ms([r['value'][1]-r['value'][0] for r in S if r['value'] and None not in r['value']],4)); print('; '.join(out))
line('all changed',R); D=[r for r in R if {k:v for k,v in r['was'].items()}!={k:v for k,v in r['now'].items()}]; line('v11 plays another move',D)
lo=lambda r:min(g(r,4)[0],g(r,5)[0]) if g(r,4) and g(r,5) else None
for a,b in ((0,3),(3,5),(5,8),(8,99)):
    line(f'  v11\'s move costs {a} to {b} hp over both 4 and 5 ticks',[r for r in D if lo(r) is not None and a<=lo(r)<b])
bad=[r for r in R if g(r,4) and g(r,5) and min(g(r,4)[1],g(r,5)[1])>=3]; print('turns sent by the form that cost 3 hp or more over both:',len(bad),[(r['game'],r['tick'],r['got'],[round(g(r,n)[1]) for n in (4,5)],r['now']) for r in bad])
