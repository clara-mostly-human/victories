# python3 -I grade.py FILE: hp saved by each change at 3 to 6 ticks (gives up of `was` less that of `now`), without and with what is left at the end
import json,sys,math
rows=[json.loads(l) for l in open(sys.argv[1])]
def show(name,rows):
    if not rows: return
    print(f'{name}: {len(rows)} changed turns, solver at {[r["got"] for r in rows]}')
    for d in (3,4,5,6):
        x=[];y=[]
        for r in rows:
            b=[u for u in r['by'] if u['ticks']==d]
            if not b: continue
            g=b[0]['gives_up']; x.append(g[0]-g[1])
            if b[0].get('ends'): y.append(g[0]-g[1]+b[0]['ends'][1]-b[0]['ends'][0])
        if x:
            f=lambda l:(sum(l)/len(l), 1.96*math.sqrt(sum((v-sum(l)/len(l))**2 for v in l)/max(1,len(l)-1)/len(l)) if len(l)>1 else 0)
            better=sum(v>0.5 for v in x); worse=sum(v<-0.5 for v in x)
            print(f'  {d} ticks ({len(x)}): hp saved {f(x)[0]:+.1f} ± {f(x)[1]:.1f}, better {better}, worse {worse}'+(f'; with the end worth {f(y)[0]:+.1f} ± {f(y)[1]:.1f}' if y else ''), [round(v) for v in x])
show('in sight',[r for r in rows if r['sight']]); show('out of sight',[r for r in rows if not r['sight']])
