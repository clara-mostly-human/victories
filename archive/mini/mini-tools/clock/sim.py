# sim.py: rules for the time a move, replayed over real games with their real extra charges; each game also carried on to tick 599 (the worst case) with extra charges drawn from that game's own
import json,math,random,statistics as st,sys
G=json.load(open('/private/tmp/claude-501/s/780094771699/scratchpad/clock/ticks.json')); random.seed(3)
G=[g for g in G if len(sys.argv)<2 or g['opp']==sys.argv[1]]
A=json.load(open('/private/tmp/claude-501/s/780094771699/scratchpad/clock/ticks.json'))
N=sorted(len(g['T'])+1 for g in A); import bisect
S=[1-bisect.bisect_right(N,t)/len(N) for t in range(601)]   # share of games still running after tick t
def now(W,L=600):
    def f(t,left): return min(W,2*max(max(left-25000,0)//max(600-t,1)-125,0),L)
    return f
def share(M,floor=60,res=12000,over=95):
    # the clock is dealt out by the chance that the game gets that far: T(s)=clamp(S(s)/lam), for all s from t on, within what is left
    P=[[None]*1 for _ in range(1)]
    def f(t,left):
        room=left-res-over*(600-t)
        lo,hi=1e-6,1.0
        for _ in range(18):
            mid=(lo+hi)/2
            tot=sum(min(M,max(floor,S[s]/S[t]/mid if S[t]>0 else floor)) for s in range(t,600,6))*6
            if tot>room: lo=mid
            else: hi=mid
        return min(M,max(floor,1/hi)) if room>0 else 20
    return f
def play(f,g,on=False,cache={}):
    left=300000; caps=[]; lost=0; ex=[c-a for t,c,a in g['T'] if a is not None and a>=200] or [90]
    seq=[(t,c,a) for t,c,a in g['T']]
    if on: seq+=[(t,None,999) for t in range(seq[-1][0]+1,600)]
    for t,c,a in seq:
        if a is not None and a>=200:
            e=random.choice(ex) if c is None else c-a; T=f(t,left)
            if c is not None: caps.append((t,T)); lost+=T+e>=1000
            left-=min(T+e,1000)
        else: left-=max(c,0)
    return left,caps,lost
Q=random.sample(G,min(len(G),260))
R=[('ask 450 (today)',now(450)),('ask 600',now(600)),('ask 700, limit 700',now(700,700)),('dealt out, 550',share(550)),('dealt out, 600',share(600)),('dealt out, 650',share(650)),('dealt out, 700',share(700))]
print(len(G),'games,',len(Q),'replayed')
for n,f in R:
    X=[play(f,g) for g in Q]; W=[play(f,g,True) for g in Q[:80]]
    C=[c for x in X for c in x[1]]; b=lambda a,z:round(st.mean([T for t,T in C if a<=t<z] or [0]))
    print(f"{n:20} mean {round(st.mean(T for _,T in C))} ms, lines as {2**st.mean(math.log2(max(T,20)/450) for _,T in C):.2f} | ticks 0-99 {b(0,100)} 100-199 {b(100,200)} 200-299 {b(200,300)} 300-399 {b(300,400)} 400-499 {b(400,500)} 500+ {b(500,600)} | least left {min(x[0] for x in X)/1000:.0f} s, to tick 599 {min(x[0] for x in W)/1000:.0f} s | lost turns in 100 games {100*sum(x[2] for x in X)/len(X):.1f}")
