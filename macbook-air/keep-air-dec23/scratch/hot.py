import sys
src=open('/private/tmp/claude-502/s/621602841417/scratchpad/price.py').read().split("for lo,hi in ((1,2)")[0]
exec(src)
# what a weapon that is not ready costs its owner, the rest alike: net of the next 12 ticks (dealt less taken) for us
for lo,hi in ((1,2),(3,4),(5,7)):
    R=[r for r in rows if lo<=r[2]<=hi]
    def f(r):
        a=[0]*4
        if r[3]//2: a[r[3]//2-1]=1
        b=[0]*4
        if r[4]//2: b[r[4]//2-1]=1
        return a+b+[r[3]%2,r[4]%2]+[1-x for x in r[5]]+[r[2]-lo,r[6]/100-1,r[7]/100-1,float(r[1]==0),1]
    X=[f(r) for r in R]; Y=[(r[8],r[9]) for r in R]
    s=solve(X,Y,len(X[0]))
    print(lo,hi,len(R),'ready share',[round(sum(r[5][i] for r in R)/len(R),2) for i in range(6)],' not ready, takes/deals:',' | '.join(f'{n} {s[10+i][0]:+.2f} {s[10+i][1]:+.2f} net {s[10+i][1]-s[10+i][0]:+.2f}' for i,n in enumerate(('our gun','our push','our frost','their gun','their push','their frost'))))
