# after a wall push by X (nobody hit so in the 12 ticks before): what X and the other take in the next N ticks, the push itself left out;
# beside it the same from any tick with both free to act and no stand-off
import json,sys,collections
W=(4,8,12,20)
acc=collections.defaultdict(lambda:[0,0.0,0.0,0.0,0.0])
def add(k,mine,other): 
    a=acc[k]; a[0]+=1; a[1]+=mine; a[2]+=other; a[3]+=mine*mine; a[4]+=other*other
def game(t):
    n=len(t); hit=[[sum(d['we took'].values()) for d in t],[sum(d['they took'].values()) for d in t]]
    slam=[[('wall' in d['we took']) for d in t],[('wall' in d['they took']) for d in t]]
    for i in range(n):
        for w in W:
            if i+w>=n: continue
            for x in (0,1):
                if slam[x][i] and not any(slam[y][j] for y in (0,1) for j in range(max(0,i-12),i)):
                    add((('we','they')[x]+' slammed',w),sum(hit[x][i+1:i+1+w]),sum(hit[1-x][i+1:i+1+w]))
            d=t[i]
            if d['us']['waits'][0]==0 and d['them']['waits'][0]==0 and not (i>=4 and t[i-4]['us']['at']==d['us']['at'] and t[i-4]['them']['at']==d['them']['at']):
                add(('any tick, by us',w),sum(hit[0][i+1:i+1+w]),sum(hit[1][i+1:i+1+w]))
cur=None; t=[]
for l in sys.stdin:
    d=json.loads(l)
    if d['game']!=cur or d['tick']==0:
        if t: game(t)
        t=[]; cur=d['game']
    t.append(d)
game(t)
for k in sorted(acc):
    n,a,b,c,d=acc[k]; print('%-22s next %2d ticks: %7d times; the one who did it takes %.1f, the other %.1f'%(k[0],k[1],n,a/n,b/n))
