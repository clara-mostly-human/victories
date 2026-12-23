# distinct clean positions of the games' ticks -> keys.jsonl (id, f of both), both within DIST; waits beyond N are written as N+3
import sys,json
from load import *
import random
def key(a,b,N):
    # canonical by mirrors only; seat 0 = first fighter given
    best=None
    for mx in(0,1):
        for my in(0,1):
            f=lambda p:(20-p[0] if mx else p[0],20-p[1] if my else p[1])
            A,B=f(a),f(b); c=(A[1],A[0],B[1],B[0])
            if best is None or c<best: best=c
    q=lambda f:(f[3],min(f[4],N))+tuple(min(w,N) for w in f[5:10])+(0 if f[10]==0 else min(f[10],N),)
    return best+q(a)+q(b)
def fighters(k,N):
    w=lambda v:v if v<N else N+3
    A=[k[1],k[0],100]+[k[4],w(k[5]) if k[4] else 0]+[w(v) for v in k[6:11]]+[0 if k[11]==0 else (60 if k[11]>=N else k[11])]
    B=[k[3],k[2],100]+[k[12],w(k[13]) if k[12] else 0]+[w(v) for v in k[14:19]]+[0 if k[19]==0 else (60 if k[19]>=N else k[19])]
    return [A,B]
