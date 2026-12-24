# hp to come (0.98 of one for every tick later) from the tick a push slams, against the average of ticks with the same hp on both sides
import json,sys,collections
base=collections.defaultdict(lambda:[0,0.0,0.0]); ev=[]
def cell(d): return (min(6,int(d['us']['hp']//20)),min(6,int(d['them']['hp']//20)),d['us']['power']>0,d['them']['power']>0)
def cheb(d): return max(abs(d['us']['at'][0]-d['them']['at'][0]),abs(d['us']['at'][1]-d['them']['at'][1]))
def game(t,g):
    n=len(t); we=they=0.0; fut=[None]*(n+1); fut[n]=(0.0,0.0)
    for i in range(n-1,-1,-1):
        d=t[i]; we=sum(d['we took'].values())+0.98*we; they=sum(d['they took'].values())+0.98*they; fut[i]=(we,they)
    last=[-99,-99]; lastp=[-99,-99]
    for i in range(n):
        d=t[i]
        still=i>=4 and t[i-4]['us']['at']==d['us']['at'] and t[i-4]['them']['at']==d['them']['at']
        if d['us']['waits'][0]==0 and d['them']['waits'][0]==0 and not still:
            b=base[cell(d)]; b[0]+=1; b[1]+=fut[i][0]; b[2]+=fut[i][1]
        for x,q in ((0,'we took'),(1,'they took')):
            who=('us','them')[x]
            if 'wall' in d[q] and i-max(last)>12:
                own=sum(sum(t[j][q].values()) for j in range(i,min(n,i+5)))   # what the push itself and the 4 ticks after it bring
                ev.append((('we','they')[x]+' push into a wall',cell(d),fut[i],own,g)); 
            if d[who]['did']==2 and d[who]['waits'][4]==0 and cheb(d)<=3 and i-max(lastp)>12:
                ev.append((('we','they')[x]+' use the push within 3 tiles',cell(d),fut[i],sum(sum(t[j][q].values()) for j in range(i,min(n,i+5))),g))
            if d[who]['did']==2 and d[who]['waits'][4]==0: lastp[x]=i
            if 'wall' in d[q]: last[x]=i
cur=None;t=[];g=0
for l in sys.stdin:
    d=json.loads(l)
    if d['game']!=cur or d['tick']==0:
        if t: game(t,g); g+=1
        t=[];cur=d['game']
    t.append(d)
game(t,g)
for half in (0,1,None):
    r=collections.defaultdict(lambda:[0]+[0.0]*5)
    for k,c,f,own,g in ev:
        if half is not None and g%2!=half: continue
        b=base[c]
        if b[0]<20: continue
        a=r[k]; a[0]+=1; a[1]+=f[0]; a[2]+=f[1]; a[3]+=b[1]/b[0]; a[4]+=b[2]/b[0]; a[5]+=own
    print('games:',{0:'even',1:'odd',None:'all'}[half])
    for k in sorted(r):
        n=r[k][0]; x=[y/n for y in r[k][1:]]
        print('  %-34s %5d times: to come for us %.1f, for them %.1f; usual with that hp %.1f and %.1f; more: %+.1f and %+.1f; the push and 4 ticks after bring its owner %.1f'%(k,n,x[0],x[1],x[2],x[3],x[0]-x[2],x[1]-x[3],x[4]))
n=sum(b[0] for b in base.values()); print('usual over all',sum(b[1] for b in base.values())/n,sum(b[2] for b in base.values())/n)
